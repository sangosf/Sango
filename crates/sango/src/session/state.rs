//! The session pane's state: the active session, a watched live match,
//! and everything the screens show about them.

use super::*;

/// A live match being spectated: the watch feeding the replay player
/// its ticks (dropped with the session, which ends the watch), what it
/// says about the match, and whether playback has been brought up to
/// the live edge yet.
pub struct LiveWatch {
    pub status: std::sync::Arc<sango_spectate::watch::WatchStatus>,
    pub caught_up: bool,
    /// The match's code, for its spectate link.
    pub code: String,
    /// The LIVE badge lit: within [`update::replay::LIVE_SLACK`] of the
    /// newest move to light, past [`update::replay::LIVE_LEAVE`] to go
    /// out (kept by the spectating tick).
    pub at_live: bool,
    /// The unlock details card open, and what's typed for each player.
    pub unlock_open: bool,
    pub unlock_text: [String; 2],
    /// The viewer picked a view by hand this match: theirs from then on
    /// (until then, a stacked one turns to fit; see
    /// [`view::live_opponent_view`]).
    pub view_picked: bool,
    _watch: sango_spectate::watch::Watch,
}

impl LiveWatch {
    pub fn new(
        watch: sango_spectate::watch::Watch,
        status: std::sync::Arc<sango_spectate::watch::WatchStatus>,
        code: String,
    ) -> Self {
        Self {
            status,
            code,
            caught_up: false,
            at_live: false,
            unlock_open: false,
            unlock_text: Default::default(),
            view_picked: false,
            _watch: watch,
        }
    }

    /// Ask for the latest turn-start snapshot.
    pub fn request_snapshot(&self) {
        self._watch.request_snapshot();
    }

    /// Players' passwords (P1, P2; empty: none), given while watching.
    pub fn unlock(&self, passwords: [String; 2]) {
        self._watch.unlock(passwords);
    }

    /// Hide what `player` keeps from spectators again (the password
    /// stays known).
    pub fn lock(&self, player: usize) {
        self._watch.lock(player);
    }

    /// Show again what a locked player keeps, with their known password.
    pub fn reveal(&self, player: usize) {
        self._watch.reveal(player);
    }

    /// Whether this viewer has `player`'s password (sees what they keep
    /// from spectators).
    pub fn unlocked(&self, player: usize) -> bool {
        self.status.joined().is_some_and(|j| j.access.get(player).is_some_and(|a| a.with_password))
    }

    /// Ask for a snapshot of now (a player's Sango makes one).
    pub fn request_fresh_snapshot(&self) {
        self._watch.request_fresh_snapshot();
    }
}

/// Session presentation and one owned desktop runtime.
pub struct State {
    pub(super) active: Option<runtime::RunningSession>,
    /// Count of sessions ever installed — bumped by
    /// [`install`](Self::install), and the frame
    /// [`subscription`]'s identity for the active session. Keying the
    /// wake stream by anything address-based (the `Notify` Arc's
    /// pointer) would be ABA-prone: a new session can allocate at a
    /// dropped one's address, and iced would keep the old stream —
    /// parked on the old Notify — instead of spinning up the new one.
    pub(super) session_seq: u64,
    /// PvP-only: the two sides' loaded assets + save-view panel state
    /// for the in-match setup drawers — the presentation state the
    /// session engine deliberately doesn't carry. Set alongside
    /// `active` when a PvP session installs, cleared on close.
    pub pvp_panes: Option<PvpPanes>,
    /// Path of the replay the active playback session is watching —
    /// what the transport bar's clip export addresses (the export job
    /// itself lives in the Replays tab, keyed by path). Set alongside
    /// `active` on watch, cleared on close.
    pub replay_path: Option<std::path::PathBuf>,
    /// The live match this session is spectating, if it is one.
    pub live: Option<LiveWatch>,
    /// A replay shown as the match its player played (Debug tab: "Show
    /// replays as matches being played"), with the frame delay its bar
    /// shows: the match screen, its netgraph made up from the network
    /// conditions tester.
    pub match_look: Option<u32>,
    /// Its netgraph's made-up network, carried from frame to frame.
    pub made_up_net: super::made_up_net::MadeUpNet,
    /// Its frame delay was moved off the match's own (which the bar
    /// otherwise follows, as the match changed it).
    pub match_look_delay_moved: bool,
    /// Post-match results, `Some` from a PvP session's natural end until the
    /// user dismisses the results screen. Deliberately not cleared by
    /// [`close_session`](State::close_session): watching the recorded replay
    /// from the results screen runs a whole replay session, and closing that
    /// should land back on the results. The App's view routes here whenever
    /// no session is active.
    pub results: Option<MatchResults>,
    /// PvP-only: the opponent's save-view side panel, shown when
    /// they haven't blinded their setup. Defaults to hidden; user
    /// opens it via the edge handle. The drawer slides in from the
    /// screen edge and the edge handle rides its moving inner edge.
    pub opponent_panel: anim::Overlay,
    /// PvP-only: the local player's save-view side panel. Defaults
    /// to hidden; user toggles it via the red toolbar button. Slides
    /// the same way as [`opponent_panel`](Self::opponent_panel).
    pub self_panel: anim::Overlay,
    /// Combined keyboard + gamepad held state. Updated from
    /// the input event stream; the user's Mapping resolves it
    /// into GBA joyflags each event.
    pub input_held: crate::platform::input::HeldState,
    /// Pointer-as-stylus state over the emulator surface, for the DS's
    /// touch screen. Fed by the framebuffer widget's mouse area; folded
    /// into the session input alongside the joyflags.
    pub stylus: Stylus,
    /// Last value of `mapping.speed_up_held(...)` so we can
    /// detect the falling/rising edge and only call set_speed
    /// when it actually flips.
    pub speed_up_engaged: bool,
    /// Whether the Swap screens / Swap screen emphasis hotkeys were held
    /// at the last input, so each press flips its setting once.
    pub display_hotkeys_held: [bool; 2],
    /// In-session Settings overlay. Toggled by the Settings
    /// icon in the status bar (`Message::OpenSettings`) and the
    /// "back to session" button on the overlay itself
    /// (`Message::CloseSettings`). The emulator keeps running
    /// underneath; we just swap what `App::view` renders.
    pub settings: anim::Overlay,
    /// PvP-only, a match spectators can watch: this player's spectator
    /// settings over the match (the Spectate tab's), changeable mid-match.
    pub spectator_settings: anim::Overlay,
    /// PvP-only: the "are you sure?" modal that gates the
    /// Disconnect item in the options menu. Disconnect tears the
    /// session down mid-match (same as Close), so the confirm
    /// keeps a stray click from costing the user a real game.
    pub disconnect: anim::Overlay,
    /// PvP-only: compact frame-delay slider popover above the persistent
    /// telemetry bar. The telemetry itself has no collapsed state.
    pub frame_delay_control: anim::Overlay,
    /// PvP-only: the network conditions flyout, beside the frame-delay
    /// one (shown when the Debug tab's tester tick is on). The conditions
    /// themselves are `sango_net::netsim`'s, not the session's.
    pub net_sim_control: anim::Overlay,
    /// The flyout edits both directions at once.
    pub net_sim_linked: bool,
    /// Latest GBA framebuffer (post upscale filter), presented by the
    /// [`crate::platform::video::framebuffer`] shader widget. Refreshed in
    /// [`Message::UpdateFramebuffer`] (which the session subscription
    /// fires once per emulator vblank). `None` between sessions and
    /// before the first frame lands.
    pub current_frame: Option<crate::platform::video::framebuffer::Frame>,
    /// Monotonic counter stamped into each [`current_frame`] so the
    /// framebuffer pipeline can skip re-uploading when the same frame
    /// is presented twice (a UI redraw with no new emu frame).
    pub frame_revision: u64,
    /// The newest frame number of the main screen's shared images seen.
    pub shared_frame_seen: Option<u64>,
    /// When the game screen's last new frames arrived, for the Show FPS
    /// chip.
    pub fps: FpsMeter,
    /// Replay-only: the opponent's screen while the PiP toggle is on,
    /// drawn as a picture-in-picture inset by the session view. `None`
    /// whenever the PiP isn't live. Rebuilt alongside
    /// [`current_frame`](Self::current_frame) each emu frame.
    pub pip_frame: Option<crate::platform::video::framebuffer::Frame>,
    /// A live viewer's frames for a view change still waiting for them
    /// (see [`view::hold_frames`]).
    pub(crate) held_frames: view::HeldFrames,
    /// A live viewer's view change waiting for those frames (see
    /// [`view::live_opponent_view`]); a new session starts with none.
    pub(crate) view_hold: view::ViewHoldState,
    /// [`frame_revision`](Self::frame_revision)'s twin for the PiP
    /// surface (a separate GPU texture with its own upload dedupe).
    pub pip_revision: u64,
    /// The DS layout each framebuffer pane (main, then opponent/inset)
    /// was last drawn with, published by its GPU pass for the stylus and
    /// the touch marker (see
    /// [`DsPresent`](crate::platform::video::framebuffer::DsPresent)); the
    /// third is the bottom screen's own game window (the top screen's, or
    /// the one game window, uses the main pane's).
    pub ds_published: [std::sync::Arc<std::sync::Mutex<Option<crate::platform::video::framebuffer::Published>>>; 3],
    /// Rolling window of PvP telemetry snapshots (newest at the back),
    /// sampled once per frame from the [`Message::UpdateFramebuffer`] handler
    /// and drawn as sparklines in the persistent PvP status panel. Capped at
    /// [`METRIC_HISTORY_LEN`]; cleared whenever the active session is not a
    /// live PvP match.
    pub metric_history: std::collections::VecDeque<MetricSample>,
    /// PvP-only: the telemetry bar's height as last laid out, kept free
    /// above the game screen too so the bar doesn't push the screen up
    /// off the window's centre.
    pub telemetry_height: f32,
    /// Replay-only: scrub-bar interaction state (drag preview, the
    /// floating hover thumbnail, and the bookkeeping that ties them to
    /// the running playback session). Inert outside a replay session.
    pub scrub: Scrub,
    /// Wall-clock of the last cursor movement over the session
    /// view — drives the floating controls' auto-hide. Bumped by
    /// [`Message::MouseMoved`] and on session start
    /// ([`State::install`]).
    pub last_mouse_move: std::time::Instant,
    /// Cursor is currently over the floating controls bar — pins
    /// it visible regardless of the idle timer.
    pub controls_hovered: bool,
    /// A replay's or live match's bar sent away by a right-click off
    /// it, without waiting for the idle timer: hidden (a paused replay
    /// too) until the cursor next moves.
    pub controls_dismissed: bool,
    /// The mouse cursor is hidden over the game: it sat still long enough,
    /// and the floating controls are away too.
    pub cursor_hidden: bool,
    /// A transport-bar dropdown is open — pins the bar (and its hover
    /// strip) like `controls_hovered` does, which can't cover this
    /// case itself: see [`Message::BarMenuToggled`].
    pub bar_menu_open: bool,
    /// What a copy button just put on the clipboard: its tooltip says
    /// "Copied!" until the cursor leaves it.
    pub copied: Option<Copied>,
    /// Instant the current Esc hold started, `None` while Esc is up.
    /// Armed on the first [`Message::EscPressed`] of a physical hold
    /// (key repeat re-fires the message but not the arm), cleared on
    /// [`Message::EscReleased`]. Drives hold-to-quit: the view draws
    /// the exit overlay for the whole hold, and at [`ESC_QUIT_HOLD`]
    /// the [`update`](State::update) wrapper tears the session down.
    pub esc_hold: Option<std::time::Instant>,
    /// The priming wait the session is in and when it started, `None`
    /// whenever it isn't in one. Stamped by the frame handler (which
    /// the wait's own redraw tick keeps firing, since a pair that isn't
    /// running publishes no frames) so the notice can count the wait
    /// up. Re-stamped when the wait *changes* — our own walk giving way
    /// to the wait on the peer's is a new wait, and carrying the first
    /// one's clock into it would overstate how long the opponent has
    /// been holding things up.
    pub prime_wait_since: Option<(Priming, std::time::Instant)>,
    /// Show/hide transition for the floating controls bar. Synced
    /// after every update: shown while the mouse moved recently,
    /// the cursor rests on the bar, any overlay is open, a scrub
    /// is in flight, or a replay is paused. Unlike the [`anim::Overlay`]
    /// fields above it has no companion bool — its target is recomputed
    /// from those inputs each update rather than toggled by a handler.
    pub controls_anim: anim::Transition,
}

impl Default for State {
    fn default() -> Self {
        Self {
            active: None,
            session_seq: 0,
            pvp_panes: None,
            replay_path: None,
            live: None,
            match_look: None,
            made_up_net: Default::default(),
            match_look_delay_moved: false,
            results: None,
            opponent_panel: anim::Overlay::new(false),
            self_panel: anim::Overlay::new(false),
            input_held: crate::platform::input::HeldState::default(),
            stylus: Stylus::default(),
            speed_up_engaged: false,
            display_hotkeys_held: [false; 2],
            settings: anim::Overlay::new(false),
            spectator_settings: anim::Overlay::new(false),
            disconnect: anim::Overlay::new(false),
            frame_delay_control: anim::Overlay::new(false),
            net_sim_control: anim::Overlay::new(false),
            net_sim_linked: true,
            current_frame: None,
            frame_revision: 0,
            shared_frame_seen: None,
            fps: FpsMeter::default(),
            pip_frame: None,
            held_frames: Default::default(),
            view_hold: Default::default(),
            pip_revision: 0,
            ds_published: Default::default(),
            metric_history: std::collections::VecDeque::new(),
            telemetry_height: 0.0,
            scrub: Scrub::default(),
            last_mouse_move: std::time::Instant::now(),
            controls_hovered: false,
            controls_dismissed: false,
            cursor_hidden: false,
            bar_menu_open: false,
            copied: None,
            esc_hold: None,
            prime_wait_since: None,
            controls_anim: anim::Transition::new(true),
        }
    }
}

impl State {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active(&self) -> Option<&(dyn Session + 'static)> {
        self.active.as_deref()
    }

    /// Whether a session is running.
    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    /// Start an orderly application shutdown. PvP returns a completion token
    /// because its supervisor must get a chance to send `Goodbye` before the
    /// process runtime disappears. Give the spectator upload time to report
    /// the result to the relay within that same shutdown deadline.
    pub(crate) fn request_app_close(&self) -> Option<impl std::future::Future<Output = ()> + use<>> {
        let done = self
            .active_as::<pvp::PvpSession>()
            .map(|session| {
                session.note_local_quit();
                session.supervisor_done()
            });
        if let Some(session) = self.active.as_ref() {
            session.request_close();
        }
        let done = done?;
        let status = self
            .pvp_panes
            .as_ref()
            .and_then(|panes| panes.spectate.as_ref())
            .and_then(|info| info.status.clone());
        Some(async move {
            let upload = async move {
                if let Some(status) = status {
                    status.wait_finished().await;
                }
            };
            tokio::join!(done.cancelled(), upload);
        })
    }

    /// The active session as concrete kind `T` — `None` while idle or
    /// when a different kind is running.
    pub fn active_as<T: Session>(&self) -> Option<&T> {
        self.active.as_deref().and_then(|s| s.downcast_ref())
    }

    /// Where the active session stands on its priming walk, or `None`
    /// once it is simply running. The [`subscription`] reads it to keep
    /// redraws coming while nothing is producing frames, the frame
    /// handler to stamp [`prime_wait_since`](Self::prime_wait_since), and
    /// the views to draw the notice over the session's own screen.
    pub fn prime_wait(&self) -> Option<Priming> {
        self.active.as_deref()?.priming()
    }
}

/// A live viewer's boot, its snapshot's loading and its catch-up are one
/// wait to the one watching: its clock runs on through them.
pub(super) fn one_wait(a: &sango_session::Priming, b: &sango_session::Priming) -> bool {
    use sango_session::Priming as P;
    let joining = |p: &P| matches!(p, P::Playback | P::LiveLoading | P::LiveCatchingUp { .. });
    joining(a) && joining(b)
}
