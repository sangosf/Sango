//! What the host's transport bar and overlays set and read: the
//! opponent view and the swap, pausing and speed, a live match's
//! joining and pacing, the recorded inputs, and seeking.

use super::*;

impl ReplaySession {
    /// Turn the auxiliary opponent surface on or off. While playing, it
    /// appears on the next published frame; on a paused replay it is
    /// re-blitted from the current frame's snapshot immediately. The host
    /// decides whether that surface is an inset or an equal second pane.
    pub fn set_opponent_visible(&self, visible: bool) {
        self.surfaces.set_pip_visible(visible);
        self.refresh_paused_frame();
    }

    /// [`set_opponent_visible`](Self::set_opponent_visible), only when it
    /// changes: what a live viewer's window says every repaint (its other
    /// console drawn while a view up or held back shows it).
    pub fn keep_opponent_visible(&self, visible: bool) {
        if self.surfaces.pip_visible() != visible {
            self.set_opponent_visible(visible);
        }
    }

    /// Whether the main screen shows the opponent's perspective — drives
    /// the transport bar toggle's lit state.
    pub fn swap_perspective(&self) -> bool {
        self.swap_perspective.load(Ordering::Relaxed)
    }

    /// Swap which perspective the main screen shows. Takes effect on
    /// the next published frame while playing, immediately while paused
    /// — like the PiP.
    pub fn toggle_swap_perspective(&self) {
        self.swap_perspective.fetch_xor(true, Ordering::Relaxed);
        self.refresh_paused_frame();
    }

    /// Re-blit the current frame's snapshot so a perspective toggle
    /// takes effect immediately on a paused replay — the frame callback
    /// won't run to repaint the surfaces until playback resumes.
    /// Reading the shadow's live video buffer instead would be wrong
    /// here: after a zero-frame seek landing the shadow core has loaded
    /// state but never run, so its buffer still holds pre-seek pixels.
    ///
    /// Nearest-within-2 rather than exact: a pause can land after the
    /// next frame's input was consumed but before that frame completed
    /// and published, leaving the playhead one tick ahead of both the
    /// displayed frame and the last capture — an exact lookup misses
    /// there (and the surfaces would silently stay stale, which is the
    /// bug this fixes). The bound keeps a genuine miss (the pre-round
    /// boot window, where no snapshots exist) from jumping the paused
    /// screen to some distant keyframe; those toggles just wait for the
    /// next published frame as before.
    pub(super) fn refresh_paused_frame(&self) {
        if !self.is_paused() {
            return;
        }
        // A display renderer's picture can't come from a capture (it
        // holds the native one): draw the tick again instead. If that
        // can't be done now (a seek has the pair), its landing or the
        // drive loop, which only waits, draws it.
        if self.perspective.display_drawn() {
            if !self.perspective.redraw_paused(&self.engine.playback) {
                self.perspective.capture_shown.store(true, Ordering::Relaxed);
            }
            return;
        }
        let tick = self.current_tick();
        if let Some(snap) = self.nearest_snapshot(tick) {
            if snap.frame_index().abs_diff(tick) <= 2 {
                self.blit_snapshot(&snap);
            }
        }
    }

    pub fn is_paused(&self) -> bool {
        self.engine.paused.paused()
    }

    /// `true` until the display pair is booted and primed — the window
    /// between the session being built and its first frame, which is a
    /// priming walk long (seconds, on a DS-class game) and shows black
    /// and silent. Hosts put a notice over it; nothing else about the
    /// session is meaningful yet.
    pub fn is_booting(&self) -> bool {
        !self.engine.booted.load(Ordering::Acquire)
    }

    /// Why the boot failed, ready to show, or `None` while it is still
    /// running or has succeeded. A recording that can't be re-primed
    /// plays nothing at all, and this is the only thing left to tell
    /// the user about a session that will never show a frame.
    pub fn prime_error(&self) -> Option<String> {
        self.engine.prime_error.lock().unwrap().as_ref().map(|e| e.to_string())
    }

    /// The transport's selected base factor (1.0 = realtime). The
    /// effective rate may temporarily be higher while custom-screen
    /// fast-forwarding is active.
    pub fn speed(&self) -> f32 {
        self.speed.factor()
    }

    /// Whether the replay temporarily runs at least 2× while either
    /// player's custom screen is open.
    pub fn custom_screen_speedup(&self) -> bool {
        self.speed.custom_screen_speedup()
    }

    pub fn set_custom_screen_speedup(&self, enabled: bool) {
        self.speed.set_custom_screen_speedup(enabled);
    }

    /// Toggle playback between paused and running.
    pub fn set_paused(&self, paused: bool) {
        // Unpausing at end-of-stream is a no-op — the drive loop
        // re-pauses before running a frame.
        self.engine.paused.set(paused);
    }

    /// Playhead position on the seek bar: the recorded-frame index =
    /// cumulative input pairs consumed. Freezes during the input-less
    /// inter-round animation (so it rests on the round mark while it
    /// plays), and reaches `total_ticks` exactly when the replay finishes.
    pub fn current_tick(&self) -> u32 {
        self.engine.cursor.load(Ordering::Relaxed)
    }

    pub fn total_ticks(&self) -> u32 {
        self.input_display.inputs.len() as u32
    }

    /// Jump a live match's player to a turn-start snapshot (zstd bytes
    /// as the sending side makes them, see [`crate::pvp::snapshots`])
    /// taken at the start of input `frame`, and play on from there.
    /// `false` if the player isn't up yet or the snapshot doesn't
    /// unpack. Unpacks on the calling thread: a host with a window
    /// unpacks elsewhere and calls [`jump_to_raw_state`](Self::jump_to_raw_state).
    pub fn jump_to_state(&self, compressed: &[u8], frame: u32) -> bool {
        let Ok(raw) = crate::pvp::snapshots::decompress(compressed) else {
            return false;
        };
        self.jump_to_raw_state(Arc::new(raw), frame)
    }

    /// [`jump_to_state`](Self::jump_to_state) with the snapshot already
    /// unpacked. The drive loop makes the jump on its next tick (loading
    /// a whole pair's state takes milliseconds, not the window's to
    /// spend), so the playhead moves a tick later; `false` only if the
    /// player isn't up yet.
    ///
    /// A paused player's drive loop is parked, so that one jumps here
    /// and now.
    pub fn jump_to_raw_state(&self, raw: Arc<Vec<u8>>, frame: u32) -> bool {
        if self.is_booting() {
            return false;
        }
        *self.engine.jump.lock().unwrap() = Some((frame, raw));
        // A seek holding the pair: the jump stays queued for the drive
        // loop rather than the window waiting out the walk.
        if self.is_paused() {
            if let Ok(mut guard) = self.engine.playback.try_lock() {
                if let Some(pb) = guard.as_mut() {
                    workers::apply_jump(&self.engine.jump, &self.engine.cursor, &self.engine.shown_from, &self.perspective, pb, &self.engine.held);
                }
            }
        }
        true
    }

    /// Where a live match's viewer is in joining: waiting for its first
    /// snapshot, or catching up from it; `None` once it shows the match
    /// (or isn't a live viewer).
    pub fn live_joining(&self) -> Option<crate::Priming> {
        if let Some(since) = *self.engine.joining.lock().unwrap() {
            return Some(crate::Priming::LiveCatchingUp { since });
        }
        self.engine.held.load(Ordering::Relaxed).then_some(crate::Priming::LiveLoading)
    }

    /// A joining live viewer plays on with no snapshot to start from (none
    /// came): from the start, walking up to the live edge.
    pub fn release_live_hold(&self) {
        self.engine.held.store(false, Ordering::Relaxed);
    }

    /// Hold playback `ticks` behind a live match's edge: at the match's
    /// own speed, and faster during Custom Screens while behind it;
    /// `None` to stop (the viewer is looking around). The user's own
    /// speed setting is untouched.
    pub fn set_live_target(&self, ticks: Option<u32>) {
        self.speed.set_live_target(ticks.unwrap_or(0));
    }

    /// The live trim playback is running at (1 when not holding).
    pub fn live_trim(&self) -> f32 {
        self.speed.live_trim()
    }

    /// Behind a live match's target: catching up during Custom Screens,
    /// or waiting for the next one to.
    pub fn live_behind(&self) -> bool {
        self.speed.live_behind()
    }

    /// A live match being spectated: its rows are still arriving.
    pub fn is_live(&self) -> bool {
        !self.input_display.inputs.is_complete()
    }

    /// Caught up with a live match: the playhead is at the last row that
    /// has arrived, waiting for more.
    pub fn waiting_for_live(&self) -> bool {
        self.is_live() && self.current_tick() >= self.total_ticks()
    }

    /// The recorded (local, remote) joyflags behind the frame at
    /// `tick`. The playhead coordinate counts input pairs consumed,
    /// so the pair that produced tick `t` is index `t - 1`;
    /// all-released at tick 0, before anything has been consumed.
    /// While the playhead is frozen (the input-less inter-round
    /// animation), this holds the round's last pair.
    pub fn input_at(&self, tick: u32) -> (u16, u16) {
        let local = self.input_display.local_player;
        let keys = |player: usize| {
            self.row_at(player, tick)
                .map(|row| (row[player].keys & sango_match::keys::MASK) as u16)
                .unwrap_or(0)
        };
        (keys(local), keys(1 - local))
    }

    /// Whether this viewer is shown `item` of `player`'s (always, but for
    /// a live match's viewer).
    pub fn shows(&self, player: usize, item: u32) -> bool {
        self.hiding.as_ref().is_none_or(|h| !h.hides(player, item))
    }

    /// The input row `player`'s pad shows at `tick`: for a live match's
    /// viewer, while that player's Custom Screen is open and they keep
    /// their inputs there from spectators, nothing pressed (their presses
    /// there tell the cards picked; the row it opened at, held, kept L or
    /// R down the whole time).
    fn row_at(&self, player: usize, tick: u32) -> Option<[sango_match::HostInput; 2]> {
        use sango_match::spectator::INPUTS_IN_CUSTOM;
        let hides = self.hiding.as_ref().is_some_and(|h| h.hides(player, INPUTS_IN_CUSTOM));
        let mut row = tick.checked_sub(1).and_then(|i| self.input_display.inputs.get(i as usize))?;
        if hides && self.speed.custom_from(player).is_some_and(|from| tick > from) {
            row[player.min(1)] = sango_match::HostInput::default();
        }
        Some(row)
    }

    /// The recorded (local, remote) touch positions behind the frame
    /// at `tick`, in the touch screen's own pixels — same playhead
    /// coordinate as [`Self::input_at`]. `None` for a side that wasn't
    /// touching, and always for a console with no touch screen.
    pub fn touch_at(&self, tick: u32) -> (Option<(u16, u16)>, Option<(u16, u16)>) {
        let local = self.input_display.local_player;
        let touch = |player: usize| self.row_at(player, tick).and_then(|row| row[player].touch);
        (touch(local), touch(1 - local))
    }

    /// (local, remote) nicknames from the replay metadata — the
    /// input display chips' captions. Either may be empty.
    pub fn nicknames(&self) -> (&str, &str) {
        (&self.input_display.nicknames.0, &self.input_display.nicknames.1)
    }

    /// The recording header, retained for viewer presentation (filename
    /// lives with the host, while game/mode/players/date live here).
    /// The recording's own player (0 = player 1): the perspective shown
    /// unless swapped.
    pub fn local_player(&self) -> usize {
        self.engine.local_player
    }

    pub fn metadata(&self) -> &sango_replay::Metadata {
        &self.metadata
    }

    /// Highest tick the background prefetcher has reached, for the
    /// progress overlay on the scrub bar. Hits `total_ticks` when the
    /// prefetcher has run to completion.
    pub fn prefetch_progress(&self) -> u32 {
        self.engine.prefetch_progress.load(Ordering::Relaxed)
    }

    /// Recorded-frame index of each inter-round transition — the marks the
    /// scrubber draws. These sit on the same scale as the playhead
    /// ([`Self::current_tick`]), so a mark coincides exactly with the
    /// playhead as it crosses.
    ///
    /// A recording says nothing about its own rounds, so these come from
    /// the games' telemetry: complete from the first frame when the host
    /// had the recording's analysis to hand in, and otherwise arriving
    /// one at a time as the prefetch pass reaches them. Empty until the
    /// pass finds the second round — a single-round replay stays that
    /// way.
    pub fn round_boundaries(&self) -> Vec<u32> {
        self.round_boundaries.lock().unwrap().clone()
    }

    /// Jump the playhead to `target`, asynchronously. Records the request
    /// on the seek controller and returns immediately; the seek worker
    /// runs the capture load + frame catch-up on its own thread, and
    /// newer requests supersede in-flight ones mid-chase. With
    /// `resume_after`, playback unpauses once the chase lands (unless a
    /// newer request took over) — used by scrub commits, which pause
    /// playback for the duration of the drag.
    pub fn seek_to(&self, target: u32, resume_after: bool) {
        self.seek_ctrl().request(target.min(self.total_ticks()), resume_after);
    }

    /// Target of the in-flight seek, if any — lets the UI draw the
    /// playhead where it's headed instead of snapping back to the
    /// pre-seek tick until the chase lands.
    pub fn pending_seek_target(&self) -> Option<u32> {
        self.seek_ctrl().pending_target()
    }

    /// True while an in-flight seek will unpause playback on landing.
    /// The thread is paused for the chase's duration, but the session
    /// is logically still playing — the transport shouldn't flip to
    /// the paused state.
    pub fn seek_will_resume(&self) -> bool {
        self.seek_ctrl().resume_pending()
    }

    /// Withdraw an in-flight seek's pending resume, keeping playback
    /// paused once it lands.
    pub fn cancel_seek_resume(&self) {
        self.seek_ctrl().clear_resume();
    }

    fn seek_ctrl(&self) -> &SeekController {
        &self.engine.seek
    }
}
