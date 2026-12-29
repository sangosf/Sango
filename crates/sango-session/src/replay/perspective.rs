//! Which seat lands on which surface, with which display renderer,
//! shared by the drive loop, the seek worker's landings and paused
//! redraws.

use super::*;

/// How far back a paused redraw from the window may start to settle a
/// renderer ([`sango_match::Replay::redraw`]): a few ticks' work, which
/// the rewind ring just behind has whenever the ticks were played. What
/// needs more the drive loop settles while it waits
/// ([`Perspective::settle_needed`]).
const WINDOW_REDRAW_REACH: u32 = sango_match::replay::SETTLE_LEAD + 2;

/// The same for the drive loop, which only waits meanwhile: as far as
/// the keyframes are apart.
pub(super) const DRIVE_REDRAW_REACH: u32 = sango_match::replay::KEYFRAME_INTERVAL + sango_match::replay::SETTLE_LEAD;

/// The display surfaces an SIO playback session publishes into, plus
/// the perspective toggles that pick which core lands where — shared
/// between the drive loop, the seek worker's landing publisher, and
/// paused-frame blits so the paths can't drift.
#[derive(Clone)]
pub(super) struct Perspective {
    /// Mirrors `swap_perspective` as a seat number, for the engine's
    /// audio pull.
    pub(super) shown_seat: Arc<AtomicUsize>,
    /// The seat the main screen shows now: after a swap, the one before
    /// until the newly picked seat's display renderer has drawn (it
    /// takes a moment to start), so its native picture never shows.
    pub(super) displayed: Arc<AtomicUsize>,
    /// The seat the main screen was last published from: a swap shown
    /// since (wherever `displayed` moved) is a change from it.
    pub(super) published_seat: Arc<AtomicUsize>,
    /// A live match being watched: a seat on screen neither as the main
    /// picture nor the opponent view isn't drawn (its display renderer
    /// kept, idle), so a high resolution costs one seat's drawing, not
    /// two. A replay draws both, for its captures (seeking, pausing).
    pub(super) idle_hidden: bool,
    /// Whether each seat draws, as last set (`None`: not yet).
    pub(super) rendering: Arc<Mutex<[Option<bool>; 2]>>,
    pub(super) surfaces: Surfaces,
    pub(super) swap_perspective: Arc<AtomicBool>,
    pub(super) local_player: usize,
    /// The host's display renderer, as [`ReplaySession::display_renderer`]
    /// holds it, and what each seat was last set to (renderer bits). The
    /// shown seat gets it, the other one the inset's while it is on
    /// screen (the opponent view); otherwise that one stays native.
    pub(super) display_renderer: Arc<AtomicU32>,
    /// The host's renderer for the picture-in-picture: the main one at no
    /// more than the inset is drawn at ([`crate::Session::set_pip_display_renderer`]).
    pub(super) pip_renderer: Arc<AtomicU32>,
    /// Counts the window's paused redraws: a change the window could
    /// draw only partly (its redraws stay short) is settled by the drive
    /// loop while it waits, once per change ([`Self::settle_needed`]).
    pub(super) redraw_gen: Arc<AtomicU32>,
    /// The paused picture is a capture's (native) while a display
    /// renderer draws: a seek's landing, a redraw that couldn't be done.
    /// Drawn again by the drive loop ([`Self::settle_needed`]).
    pub(super) capture_shown: Arc<AtomicBool>,
    pub(super) display_applied: Arc<Mutex<[Option<u32>; 2]>>,
    /// Watching live: ticks in a row the main picture was held because
    /// it came out at another size than its renderer draws at (a
    /// console's native picture, the software renderer's, in its
    /// place); see [`Self::publish_live`].
    pub(super) held_odd: Arc<AtomicU32>,
    /// One seat's composite frame size at native resolution.
    pub(super) native_size: (u32, u32),
    /// The buffers the next live frames are read into (main, other),
    /// swapped with the surfaces' as they are published.
    pub(super) spare: Arc<Mutex<[Vec<u8>; 2]>>,
}

impl Perspective {
    /// Put the pair's live frames up: the shown seat at its display
    /// renderer's resolution (switching the renderer first if the host's
    /// choice or the shown seat changed), the other seat native.
    pub(super) fn publish_live(&self, pb: &mut sango_match::Replay) {
        let shown = self.settle_shown(pb);
        // The main screen changed seats since the last publish (a swap
        // shown, here or by the joining walk): the inset's last picture
        // is the seat now up there, drawn at the inset's size.
        let swapped = self.published_seat.swap(shown, Ordering::Relaxed) != shown;
        // Into buffers kept from the frames before: a display renderer's
        // frame is megabytes, too big to allocate every tick.
        let mut spare = self.spare.lock().unwrap();
        let [main_buf, other_buf] = &mut *spare;
        // (At a finished recording's end nothing more will come to settle
        // it: as it is.)
        let ended = pb.at_end() && !pb.waiting_for_more();
        // The main picture too: while its renderer settles after a change
        // (another resolution: the opponent view turned on or off), the
        // console has no frame drawn with it yet and would hand over its
        // native one, the software renderer's, for a few frames. Watching
        // live, the picture up stays instead (a replay's paused redraws
        // and seeks have their own settling, from captures).
        let mut main = (!self.idle_hidden || pb.display_ready(shown) || ended)
            .then(|| pb.frame_scaled_shared(shown, main_buf).filter(|(_, f)| !f.is_empty()))
            .flatten();
        // And whatever the reason, a frame at another size than the
        // renderer it has reads back (a native one, the software
        // renderer's look, in a display renderer's place) isn't put up
        // either: the picture up stays, for at most a second (a size
        // change shows from the next frame drawn), and it is logged, to
        // find where it came from.
        if self.idle_hidden && !ended {
            let expected = self.display_applied.lock().unwrap()[shown]
                .map(sango_match::DisplayRenderer::from_bits)
                .filter(|r| r.kind != sango_match::DisplayRendererKind::Native)
                .map(|r| match r.output_scale {
                    0 => r.scale.max(1),
                    o => o.min(r.scale.max(1)),
                } as u32);
            match (&main, expected) {
                (Some((scale, _)), Some(want)) if *scale != want => {
                    let held = self.held_odd.fetch_add(1, Ordering::Relaxed);
                    if held == 0 {
                        log::warn!(
                            "replay: seat {shown}'s frame came out at {scale}x, its renderer reads back at {want}x (ready {}); the picture up stays",
                            pb.display_ready(shown)
                        );
                    }
                    if held < 60 {
                        main = None;
                    } else if held == 60 {
                        log::warn!("replay: seat {shown} still at {scale}x after a second: shown as it is");
                    }
                }
                _ => {
                    let held = self.held_odd.swap(0, Ordering::Relaxed);
                    if held > 0 {
                        log::info!("replay: seat {shown}'s frames at their renderer's size again after {held} held");
                    }
                }
            }
        }
        // The inset once its console draws with the renderer it has now:
        // until then (just changed, or back from dark, whose last frame
        // may be minutes old) it keeps the picture it had.
        self.capture_shown.store(false, Ordering::Relaxed);
        // Its console, back to the inset's renderer after a swap, isn't
        // settled for a few frames, but its last frame (the main screen's
        // until now, at the main resolution) is the right console: up at
        // once, then held until the inset's are ready.
        let other = if self.surfaces.pip_visible() && (pb.display_ready(1 - shown) || ended || swapped) {
            pb.frame_scaled_shared(1 - shown, other_buf).filter(|(_, f)| !f.is_empty())
        } else {
            None
        };
        self.surfaces.publish_shared(main, other, main_buf, other_buf);
    }

    /// Give each seat its renderer, then pick the seat to show: the one
    /// picked (the swap) once its picture is at its renderer's
    /// resolution, the one before until then. The seat the audio
    /// follows too.
    pub(super) fn settle_shown(&self, pb: &mut sango_match::Replay) -> usize {
        let picked = self.shown();
        let mut displayed = self.displayed.load(Ordering::Relaxed);
        self.apply_renderers(pb, picked, displayed);
        self.apply_rendering(pb, picked, displayed);
        if picked != displayed && pb.display_ready(picked) {
            log::info!("replay: showing seat {picked} (its display renderer is ready)");
            displayed = picked;
            self.displayed.store(displayed, Ordering::Relaxed);
        }
        self.shown_seat.store(displayed, Ordering::Relaxed);
        displayed
    }

    /// Give each seat the renderer it should draw with now: the host's
    /// for the seat picked and the seat on screen, the inset's (the same
    /// renderer at no more than the inset is drawn at) for the other one
    /// while the opponent view is up, and otherwise the host's for a seat
    /// that has one already, which keeps it (starting a display renderer
    /// takes a moment). `true` if any changed.
    fn apply_renderers(&self, pb: &mut sango_match::Replay, picked: usize, displayed: usize) -> bool {
        let want = self.display_renderer.load(Ordering::Relaxed);
        let native = sango_match::DisplayRenderer::default().to_bits();
        // The inset's: the same renderer, drawn and read back no bigger
        // than the inset shows (until the window says, the main one's).
        // Native when the main one is.
        let pip_want = {
            let pip = self.pip_renderer.load(Ordering::Relaxed);
            if want == native || pip == native {
                want
            } else {
                // The main one's kind and options (the inset's may be
                // from before they changed), at the inset's size.
                let pip = sango_match::DisplayRenderer::from_bits(pip);
                let mut r = sango_match::DisplayRenderer::from_bits(want);
                r.scale = pip.scale.max(1);
                r.output_scale = pip.output_scale;
                r.to_bits()
            }
        };
        let mut applied = self.display_applied.lock().unwrap();
        let wanted: [u32; 2] = std::array::from_fn(|seat| {
            let had = applied[seat].is_some_and(|bits| bits != native);
            if seat == picked || seat == displayed {
                want
            } else if self.surfaces.pip_visible() {
                if want == native || self.pip_renderer.load(Ordering::Relaxed) != native {
                    pip_want
                } else {
                    // The inset's size not handed over yet (the opponent
                    // view just came on): as it is until it is, rather
                    // than built at the main size and again at once.
                    applied[seat].unwrap_or(native)
                }
            } else if had {
                want
            } else {
                native
            }
        });
        let mut changed = false;
        for seat in 0..2 {
            if applied[seat] != Some(wanted[seat]) {
                log::info!(
                    "replay: seat {seat} renderer {:?} -> {:?} (picked {picked}, shown {displayed}, opponent view {})",
                    applied[seat].map(sango_match::DisplayRenderer::from_bits),
                    sango_match::DisplayRenderer::from_bits(wanted[seat]),
                    self.surfaces.pip_visible()
                );
                pb.set_display_renderer(
                    seat,
                    sango_match::DisplayRenderer::from_bits(wanted[seat]),
                    self.native_size,
                );
                applied[seat] = Some(wanted[seat]);
                changed = true;
            }
        }
        changed
    }

    /// While paused: draw the current tick again with the renderers as
    /// they should be now, at their resolution. `false` if it couldn't
    /// (nothing booted, or no capture to step from).
    ///
    /// Called from the window: while a seek holds the pair (its whole
    /// walk) it doesn't wait, and the caller falls back to a capture; the
    /// seek's landing draws the frame anyway.
    pub(super) fn redraw_paused(&self, playback: &SharedPlayback) -> bool {
        self.redraw_gen.fetch_add(1, Ordering::Relaxed);
        self.redraw_paused_within(playback, WINDOW_REDRAW_REACH, &|| false)
    }

    /// [`redraw_paused`](Self::redraw_paused), settling a renderer from a
    /// capture up to `reach` ticks back ([`sango_match::Replay::redraw`]).
    pub(super) fn redraw_paused_within(&self, playback: &SharedPlayback, reach: u32, stop: &dyn Fn() -> bool) -> bool {
        let Ok(mut guard) = playback.try_lock() else { return false };
        let Some(pb) = guard.as_mut() else { return false };
        self.redraw(pb, reach, stop)
    }

    /// Whether a display renderer draws the picture (not the console's
    /// own, the software one): a capture, which only holds the native
    /// picture, is then not to be shown in its place.
    pub(super) fn display_drawn(&self) -> bool {
        self.display_renderer.load(Ordering::Relaxed) != sango_match::DisplayRenderer::default().to_bits()
    }

    /// Draw the tick `pb` is at again and put it up.
    pub(super) fn redraw(&self, pb: &mut sango_match::Replay, reach: u32, stop: &dyn Fn() -> bool) -> bool {
        let picked = self.shown();
        let displayed = self.displayed.load(Ordering::Relaxed);
        self.apply_renderers(pb, picked, displayed);
        // Drawing before the walk, so a seat back from dark is drawn in it.
        self.apply_rendering(pb, picked, displayed);
        if !pb.redraw(reach, self.shown_seats(picked, displayed), stop) {
            return false;
        }
        self.publish_live(pb);
        true
    }

    /// The seats on screen: the one picked and the one shown (the same
    /// but in a swap), both while the opponent view is up.
    fn shown_seats(&self, picked: usize, displayed: usize) -> [bool; 2] {
        let both = self.surfaces.pip_visible();
        std::array::from_fn(|seat| both || seat == picked || seat == displayed)
    }

    /// A live viewer's consoles draw only while on screen
    /// ([`Self::idle_hidden`]).
    fn apply_rendering(&self, pb: &mut sango_match::Replay, picked: usize, displayed: usize) {
        if !self.idle_hidden {
            return;
        }
        let on = self.shown_seats(picked, displayed);
        let mut rendering = self.rendering.lock().unwrap();
        for seat in 0..2 {
            if rendering[seat] != Some(on[seat]) {
                pb.set_seat_render(seat, on[seat]);
                rendering[seat] = Some(on[seat]);
            }
        }
    }

    /// Whether a paused picture is not yet what it should be: a swap not
    /// on screen yet, or a seat on screen still settling its renderer.
    pub(super) fn settle_needed(&self, pb: &mut sango_match::Replay) -> bool {
        let picked = self.picked();
        let displayed = self.displayed.load(Ordering::Relaxed);
        let seats = self.shown_seats(picked, displayed);
        picked != displayed
            || self.capture_shown.load(Ordering::Relaxed)
            || (0..2).any(|seat| seats[seat] && !pb.display_ready(seat))
    }

    /// The seat picked for the main screen (the swap), without moving the
    /// sound to it as [`shown`](Self::shown) does.
    fn picked(&self) -> usize {
        if self.swap_perspective.load(Ordering::Relaxed) {
            1 - self.local_player
        } else {
            self.local_player
        }
    }

    /// Which seat the main screen currently shows.
    fn shown(&self) -> usize {
        let shown = if self.swap_perspective.load(Ordering::Relaxed) {
            1 - self.local_player
        } else {
            self.local_player
        };
        // The audio pull follows the picture.
        self.shown_seat.store(shown, Ordering::Relaxed);
        shown
    }

    /// Publish a capture's frames — live or landed, the player draws no
    /// distinction and neither does this.
    pub(super) fn publish_frames(&self, frames: &sango_match::LiveFrames) {
        self.capture_shown.store(self.display_drawn(), Ordering::Relaxed);
        let shown = self.shown();
        fn pick(fb: &[u8]) -> Option<&[u8]> {
            (!fb.is_empty()).then_some(fb)
        }
        self.surfaces
            .publish(pick(&frames.frames[shown]), pick(&frames.frames[1 - shown]));
    }
}
