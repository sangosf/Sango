//! The app-facing half of emulator sessions: per-session UI state,
//! Message + update + view + subscription. Owned by App as
//! `session: session::State` and routed via `Message::Session(_)`.
//!
//! Portable drivers and controls live in [`sango_session`]. `launch` resolves
//! library inputs and starts desktop workers; `runtime` owns their cleanup
//! and save persistence. Hosts install the resulting [`Launch`] through
//! [`State::install`], which also resets the presentation for the new session.
//! `update` holds each session kind's controls and the [`update::Effect`]s
//! they hand the App; `view` only renders.

mod launch;
mod recording;
mod results;
mod runtime;
mod stylus;
pub use launch::{build_live_playback, build_playback, spawn_pvp, spawn_singleplayer, spawn_training, Launch};
pub use runtime::PrefetchStatsFeed;

pub mod scrubber;
pub mod update;
pub mod view;

pub use sango_session::{pvp, replay, singleplayer, training, Priming, Session};

use crate::config;
use crate::i18n::t;
use crate::platform::audio;
use crate::platform::video::framebuffer::Effect;
use crate::ui::anim;
use crate::ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use crate::ui::widgets;
use iced::widget::canvas::{self, Canvas, Frame, LineCap, Path, Stroke};
use iced::widget::space::horizontal as horizontal_space;
use iced::widget::{button, container, stack, text};
use iced::{mouse, Alignment, Color, Element, Fill, Length, Point, Rectangle, Renderer, Theme};
use lucide_icons::Icon;
use pvp::{MAX_FRAME_DELAY, MIN_FRAME_DELAY};
use results::capture_results;
pub use results::MatchResults;
use stylus::{Stylus, StylusEvent};
use unic_langid::LanguageIdentifier;
use update::pvp::{MetricSample, PvpPanes, METRIC_HISTORY_LEN};
use update::replay::Scrub;

/// The ping-based Frame Delay suggestion (the lobby's and the match's
/// wand) for a match of `game` over a round trip of `rtt`
/// ([`pvp::suggest_frame_delay`]).
pub fn suggest_frame_delay(game: Option<sango_library::rom::GameRef>, rtt: std::time::Duration) -> u32 {
    pvp::suggest_frame_delay(
        rtt,
        game.and_then(sango_library::game::peer_input_delay),
        game.map_or(0, sango_library::game::min_recommended_frame_delay),
    )
}

/// Session-redraw cadence while a priming walk holds the session up
/// (~30 fps), so the notice's pulse and its clock keep moving with no
/// frames coming off the pair. Purely cosmetic, and only ever alive for
/// the length of a walk.
const PRIME_WAIT_UI_TICK: std::time::Duration = std::time::Duration::from_millis(33);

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
    active: Option<runtime::RunningSession>,
    /// Count of sessions ever installed — bumped by
    /// [`install`](Self::install), and the frame
    /// [`subscription`]'s identity for the active session. Keying the
    /// wake stream by anything address-based (the `Notify` Arc's
    /// pointer) would be ABA-prone: a new session can allocate at a
    /// dropped one's address, and iced would keep the old stream —
    /// parked on the old Notify — instead of spinning up the new one.
    session_seq: u64,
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
fn one_wait(a: &sango_session::Priming, b: &sango_session::Priming) -> bool {
    use sango_session::Priming as P;
    let joining = |p: &P| matches!(p, P::Playback | P::LiveLoading | P::LiveCatchingUp { .. });
    joining(a) && joining(b)
}

/// What a copy button put on the clipboard (see [`State::copied`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Copied {
    SpectateLink,
    SpectatePassword,
}

/// Messages the session pane emits + handles. All variants are
/// inert when `state.active` is `None`.
#[derive(Debug, Clone)]
pub enum Message {
    /// Close the session and return to the previous tab.
    Close,
    /// Cursor moved anywhere over the session view. Resets the
    /// floating controls' idle timer.
    MouseMoved,
    /// Cursor entered (`true`) / left (`false`) the floating
    /// controls bar. While inside, the bar never auto-hides.
    ControlsHovered(bool),
    /// The cursor left a copy button: its tooltip names it again.
    CopiedSeen,
    /// Raw input event from the keyboard or a gamepad. The
    /// handler updates the held-state set, resolves the user's
    /// Mapping into joyflags, and pushes them to the active
    /// session. Live-session speed-up uses the same mechanism
    /// (edge-detected); replay transport keys are decoded before it.
    Input(crate::platform::input::Event),
    /// Pointer event over the emulator surface of a console with a
    /// touch screen, already mapped into that screen's pixels by the
    /// framebuffer widget. Folded into the same session input push as
    /// [`Input`](Self::Input).
    Stylus(StylusEvent),
    /// Replay-view messages (transport, scrubber, display toggles) —
    /// defined + handled in [`update::replay`].
    Replay(update::replay::Message),
    /// PvP-view messages (frame delay, setup panels, save views,
    /// disconnect confirm) — defined + handled in [`update::pvp`].
    Pvp(update::pvp::Message),
    /// Training-view messages (PiP + side-swap toggles) — defined +
    /// handled in [`update::training`].
    Training(update::training::Message),
    /// Post-match results screen messages — defined in
    /// [`view::results`]. Dismiss is handled here; WatchReplay becomes
    /// an [`update::Effect`] (building a playback session needs the scanners +
    /// config).
    Results(view::results::Message),
    /// User pressed Esc inside a session. Dismisses whichever overlay is on top
    /// (settings, disconnect confirm, or frame-delay control), if any, and arms
    /// the hold-to-quit timer — a tap never
    /// tears the session down, but holding Esc for [`ESC_QUIT_HOLD`]
    /// does (with the exit overlay counting down the hold). Routed
    /// here rather than from the InputCapture so the decision sees
    /// the current overlay state.
    EscPressed,
    /// Esc came back up — disarms hold-to-quit.
    EscReleased,
    /// Redraw/quit-check heartbeat while Esc is held, from the
    /// [`subscription`] timer branch. No handler work of its own:
    /// the elapsed-hold check lives in the [`update`](State::update)
    /// wrapper, and a paused replay (or a mid-reconnect PvP pause)
    /// produces no frame wakes to run it — this keeps the overlay
    /// filling and the quit firing anyway.
    EscHoldTick,
    /// Show the in-session Settings overlay. The emulator keeps
    /// running; only the visible body swaps. Replaces the
    /// legacy in-game pause menu.
    OpenSettings,
    /// Hide the in-session Settings overlay (the "back to
    /// session" button on the overlay's header).
    CloseSettings,
    /// Show / hide this player's spectator settings over a match.
    OpenSpectatorSettings,
    CloseSpectatorSettings,
    /// One emulator frame has landed, or `is_ended` could have
    /// flipped (PvP peer-end / disconnect / grace-timeout). The
    /// handler rebuilds the framebuffer from the active session's
    /// [`frame`](Session::frame) into [`State::current_frame`]
    /// and tears the session down if it's now ended. Fired by the
    /// session subscription, which parks on the active session's
    /// [`wake`](Session::wake) — signalled by both the frame
    /// callback and the PvP end-detection wires.
    UpdateFramebuffer,
    /// Click-swallower for modal panel chrome — keeps presses
    /// on the panel's inert regions from falling through to the
    /// dismiss-on-press backdrop layer beneath it.
    NoOp,
}

impl State {
    /// Apply a session message to the state. Anything that needs the
    /// application's configuration or library comes back as a single
    /// optional [`update::Effect`], the same way the tabs report theirs.
    pub fn update(&mut self, msg: Message, config: &config::Config) -> Option<update::Effect> {
        let effect = self.update_inner(msg, config);
        // Hold-to-quit: Esc held to the threshold tears the session
        // down, same as the Close button. Checked here on every
        // message (the 60 Hz frame wakes, plus the dedicated
        // EscHoldTick stream when the emulator is paused) instead of
        // in a handler, so it doesn't care which message crossed the
        // finish line.
        if self.esc_hold.is_some_and(|t| t.elapsed() >= ESC_QUIT_HOLD) {
            if self.active.is_some() {
                self.quit_session();
            } else {
                // The session went away mid-hold with the release
                // swallowed by the view unmount — disarm so the tick
                // subscription doesn't run forever.
                self.esc_hold = None;
            }
        }
        // Mirror each overlay's bool into its transition in one
        // place — handlers above flip them freely and the
        // animations follow, including the multi-flip paths (Esc
        // peeling, mutual-exclusion closes).
        let now = iced::time::Instant::now();
        self.settings.sync(now);
        self.spectator_settings.sync(now);
        self.disconnect.sync(now);
        self.frame_delay_control.sync(now);
        self.net_sim_control.sync(now);
        self.self_panel.sync(now);
        self.opponent_panel.sync(now);
        // Floating controls auto-hide. The per-frame
        // UpdateFramebuffer messages re-run this, so the idle
        // timer expires without needing its own timer source; a
        // paused replay (no frames) pins the bar visible anyway.
        let replay_paused = self.active_as::<replay::ReplaySession>().is_some_and(|r| r.is_paused());
        let overlay_open = self.settings.shown() || self.spectator_settings.shown() || self.disconnect.shown();
        let show_controls = self.controls_hovered
            || self.bar_menu_open
            || overlay_open
            || replay_paused
            || self.scrub.preview.is_some()
            // Clip tools stay pinned while expanded — marking in/out
            // is a multi-step interaction with idle stretches between.
            || self.scrub.tools_open
            || self.last_mouse_move.elapsed() < CONTROLS_HIDE_AFTER;
        self.controls_anim.set(show_controls, now);
        effect
    }

    /// Replace the current runtime and install its presentation in one step.
    /// Old audio and workers are released before the new stream is bound.
    pub fn install(&mut self, mut launch: Launch, binder: &audio::LateBinder, config: &config::Config) {
        self.close_session();
        if let Some(pvp) = launch.runtime.downcast_ref::<pvp::PvpSession>() {
            // The local slider remains live while an async launch is building.
            pvp.set_frame_delay(config.frame_delay);
        }
        launch.runtime.bind_audio(binder);
        self.active = Some(launch.runtime);
        // Publish the mapping now, so the drive thread reads the pads
        // from the first frame rather than from the first input event.
        self.push_input(&config.input_mapping);
        self.pvp_panes = launch.pvp_panes;
        self.replay_path = launch.replay_path;
        self.live = launch.live;
        if config.show_opponent_setup && self.pvp_panes.as_ref().is_some_and(|p| p.opponent_loaded.is_some()) {
            self.opponent_panel.open();
        }
        // Watching a live match: both players' setup drawers open from
        // the start (each still shows only as its player allows).
        if self.live.is_some() && self.pvp_panes.as_ref().is_some_and(|p| p.viewer_names.is_some()) {
            self.self_panel.open();
            self.opponent_panel.open();
        }
        self.session_seq = self.session_seq.wrapping_add(1);
        self.last_mouse_move = std::time::Instant::now();
        self.controls_anim = anim::Transition::new(true);
    }

    /// Tear down the active session: drop it, and reset every piece of
    /// per-session UI state to its default.
    ///
    /// Survivors: the install counter and the frame revisions stay
    /// monotonic (a reused revision would let the GPU skip uploading the
    /// next session's first frame), and the results card outlives the
    /// session it describes (see [`results`](Self::results)).
    pub(crate) fn close_session(&mut self) {
        // The old state — its runtime first, by field order — drops on
        // assignment, after the fresh one is built.
        *self = Self {
            session_seq: self.session_seq,
            frame_revision: self.frame_revision,
            pip_revision: self.pip_revision,
            results: self.results.take(),
            ..Self::default()
        };
    }

    fn quit_session(&mut self) {
        if let Some(session) = self.active_as::<pvp::PvpSession>() {
            session.note_local_quit();
        }
        self.close_session();
    }

    fn autosave_singleplayer(&mut self) {
        if let Some(active) = self.active.as_mut() {
            active.autosave();
        }
    }

    /// Push the local player's whole current input — the mapping's
    /// resolution of everything held, plus the stylus — to the active
    /// session. Every input-shaped event ends here, so the session
    /// always holds the latest complete picture.
    ///
    /// With SDL's gamepads up, the pads come from
    /// [`pad_poll`](crate::platform::pad_poll), which the drive thread
    /// refreshes right before each frame; the held pads here only serve
    /// the speed-up key.
    fn push_input(&self, mapping: &crate::platform::input::Mapping) {
        if let Some(s) = self.active.as_ref() {
            let touch = self.stylus.touch();
            let input = crate::platform::pad_poll::publish(mapping, &self.input_held, touch).unwrap_or(
                sango_session::HostInput {
                    keys: mapping.to_joyflags(&self.input_held),
                    touch,
                },
            );
            s.set_input(input);
        }
    }

    fn update_inner(&mut self, msg: Message, config: &config::Config) -> Option<update::Effect> {
        let mapping = &config.input_mapping;
        match msg {
            Message::Close => {
                self.quit_session();
            }
            Message::Input(ev) => {
                self.input_held.apply(&ev);
                self.push_input(mapping);
                // Live-session speed-up: only fire set_speed on the
                // rising or falling edge so we don't spam the audio sync
                // target with no-op writes. Replays use preset controls.
                let now_engaged =
                    self.active_as::<replay::ReplaySession>().is_none() && mapping.speed_up_held(&self.input_held);
                if now_engaged != self.speed_up_engaged {
                    self.speed_up_engaged = now_engaged;
                    let factor = if now_engaged { 4.0 } else { 1.0 };
                    if let Some(s) = self.active.as_ref() {
                        s.set_speed(factor);
                    }
                }
                // melonDS's display hotkeys: a press flips the setting
                // and the app keeps it, as melonDS does. Pure
                // presentation, so they work in every session kind.
                use crate::platform::input::MappedKey;
                let held = [MappedKey::SwapScreens, MappedKey::SwapEmphasis]
                    .map(|k| mapping.held(k, &self.input_held));
                let pressed = [0, 1].map(|i| held[i] && !self.display_hotkeys_held[i]);
                self.display_hotkeys_held = held;
                if pressed.contains(&true) {
                    // The configuration on screen (a live match's
                    // stacking may differ from the setting, but either
                    // stacking is the same configuration).
                    let view_setting = if self.live.is_some() {
                        config.live_opponent_view
                    } else {
                        config.opponent_view
                    };
                    // One console's top screen alone: the swaps change
                    // nothing seen, so they go to the usual configuration.
                    // Both top screens laid out as one console's keep
                    // them: they trade the consoles.
                    let key = view::layout_key(self, view_setting);
                    let key = if key.hidden && !key.both { key.with_hidden(false) } else { key };
                    let mut d = config.display(key);
                    d.swap ^= pressed[0];
                    d.swap_emphasis ^= pressed[1];
                    return Some(update::Effect::PersistDsDisplay(key, d));
                }
            }
            Message::Stylus(ev) => {
                self.stylus.apply(ev);
                self.push_input(mapping);
            }
            // Kind-specific view messages — defined + handled beside
            // the views that emit them.
            Message::Replay(m) => return update::replay::update(self, m, config),
            Message::Pvp(m) => return update::pvp::update(self, m, &config.language),
            Message::Training(m) => return update::training::update(self, m),
            Message::Results(m) => match m {
                view::results::Message::Dismiss => self.results = None,
                view::results::Message::WatchReplay => {
                    return self
                        .results
                        .as_ref()
                        .and_then(|r| r.replay_path.clone())
                        .map(update::Effect::WatchReplay);
                }
            },
            Message::EscPressed => {
                // Arm hold-to-quit on the first press of a physical
                // hold only — OS key repeat re-fires EscPressed, and
                // re-arming would push the deadline out forever.
                if self.esc_hold.is_none() {
                    self.esc_hold = Some(std::time::Instant::now());
                }
                // Peel overlays off top-down: settings, disconnect confirm,
                // then the frame-delay control. A tap stops there — tearing
                // the session down takes an explicit button action or the
                // full [`ESC_QUIT_HOLD`] hold.
                if self.settings.shown() {
                    self.settings.close();
                } else if self.spectator_settings.shown() {
                    self.spectator_settings.close();
                } else if self.disconnect.shown() {
                    self.disconnect.close();
                } else if self.frame_delay_control.shown() {
                    self.frame_delay_control.close();
                } else if self.net_sim_control.shown() {
                    self.net_sim_control.close();
                }
            }
            Message::EscReleased => {
                self.esc_hold = None;
            }
            Message::EscHoldTick => {
                // Nothing here — the hold check lives in `update`'s
                // wrapper so every message runs it; this variant only
                // exists to generate message traffic while held.
            }
            Message::MouseMoved => {
                self.last_mouse_move = std::time::Instant::now();
            }
            Message::CopiedSeen => {
                self.copied = None;
            }
            Message::ControlsHovered(h) => {
                self.controls_hovered = h;
            }
            Message::NoOp => {}
            Message::OpenSettings => {
                self.settings.open();
            }
            Message::CloseSettings => {
                self.settings.close();
            }
            Message::OpenSpectatorSettings => {
                self.spectator_settings.open();
            }
            Message::CloseSpectatorSettings => {
                self.spectator_settings.close();
            }
            Message::UpdateFramebuffer => {
                // Keep the user's .sav current while they play — see
                // `runtime::SaveBackup`. No-op for every other session kind.
                self.autosave_singleplayer();
                // Telemetry snapshot for the persistent sparklines, captured while
                // the session is borrowed below and pushed afterward. `None`
                // (no live PvP match) clears the history so a fresh match — or
                // a return to SP/replay — starts the charts clean.
                let mut sample = None;
                if let Some(session) = self.active.as_ref() {
                    // PvP self-closes when the per-game match-end
                    // hook + peer-end handshake (or grace timeout)
                    // are both satisfied. The end-detection paths
                    // each call `notify_one()` so this branch fires
                    // even after the emu thread has paused.
                    if session.is_ended() {
                        // Snapshot the finished match for the results
                        // screen before the teardown drops the session —
                        // see [`capture_results`].
                        let results = capture_results(session.as_ref(), self.pvp_panes.as_ref());
                        self.close_session();
                        self.results = results;
                    } else {
                        // Frames arrive already expanded to RGBA8; the
                        // selected effect magnifies them on the GPU at
                        // draw time.
                        // At a display renderer's resolution when one is
                        // on (a whole multiple of the native frame).
                        let reading = std::time::Instant::now();
                        let (scale, pixels) = session.frame_scaled();
                        // Sized by the session: a DS lays out two screens
                        // where a GBA has one.
                        let (width, height) = session.frame_size();
                        // The same buffer as the frame up is the same frame
                        // (a wake with no new frame): it keeps its revision,
                        // so the GPU isn't sent it again.
                        // A frame drawn into a shared image is new too.
                        let shared_frame = session.shareable_screen().and_then(|s| s.share()).and_then(|s| s.peek());
                        let same = self
                            .current_frame
                            .as_ref()
                            .is_some_and(|f| std::sync::Arc::ptr_eq(&f.pixels, &pixels))
                            && shared_frame == self.shared_frame_seen;
                        self.shared_frame_seen = shared_frame;
                        if !same {
                            self.frame_revision = self.frame_revision.wrapping_add(1);
                            self.fps.mark();
                        }
                        let main = crate::platform::video::framebuffer::Frame {
                            pixels,
                            width: width * scale,
                            height: height * scale,
                            revision: self.frame_revision,
                            // Set by the view when the renderer may share.
                            share_screen: None,
                            // Neutral placeholder — the view picks the live
                            // effect from config at draw time (see
                            // `framebuffer_view`), so the producer doesn't need
                            // to know the current filter.
                            effect: &crate::platform::video::effects::PASSTHROUGH,
                        };
                        sample = session.downcast_ref::<pvp::PvpSession>().map(MetricSample::capture);
                        // Replay PiP: the opponent's screen while the bar
                        // toggle is on.
                        let pip_before = self.pip_frame.as_ref();
                        let other = session.pip_frame_scaled().map(|(pip_scale, pixels)| {
                            if !pip_before.is_some_and(|f| std::sync::Arc::ptr_eq(&f.pixels, &pixels)) {
                                self.pip_revision = self.pip_revision.wrapping_add(1);
                            }
                            crate::platform::video::framebuffer::Frame {
                                pixels,
                                // The PiP surface shares the main
                                // screen's layout, at its own renderer's
                                // resolution.
                                width: width * pip_scale,
                                height: height * pip_scale,
                                revision: self.pip_revision,
                                // The PiP draws at a small fixed size; no
                                // upscale filter, just the plain surface.
                                effect: &crate::platform::video::effects::PASSTHROUGH,
                                share_screen: None,
                            }
                        });
                        if self.live.is_some() {
                            // A live viewer's view change waits for its
                            // frames, kept aside till then.
                            view::hold_frames(
                                main,
                                other,
                                &mut self.current_frame,
                                &mut self.pip_frame,
                                &mut self.held_frames,
                                &self.view_hold,
                                &self.ds_published[0],
                            );
                        } else {
                            self.current_frame = Some(main);
                            self.pip_frame = other;
                        }
                        sango_session::diag::note_host(0, reading.elapsed().as_micros() as u64);
                    }
                }
                match sample {
                    Some(s) => {
                        self.metric_history.push_back(s);
                        while self.metric_history.len() > METRIC_HISTORY_LEN {
                            self.metric_history.pop_front();
                        }
                    }
                    None => self.metric_history.clear(),
                }
                // Run the priming-wait clock off the same frame message:
                // stamped when a wait begins, kept while it's the same
                // wait, dropped the moment the pair starts producing
                // frames again.
                self.prime_wait_since = match (self.prime_wait(), self.prime_wait_since.take()) {
                    (None, _) => None,
                    (Some(wait), Some((started_on, at))) if started_on == wait || one_wait(&started_on, &wait) => Some((wait, at)),
                    (Some(wait), _) => Some((wait, std::time::Instant::now())),
                };
            }
        }
        None
    }
}

/// Per-emulator-frame wake stream. Yields
/// [`Message::UpdateFramebuffer`] each time someone signals the active
/// session's [`wake`](Session::wake) — the
/// per-frame callback for new screen contents, and the PvP
/// end-detection wires (peer-end packet, peer disconnect, grace
/// timeout) for state-transition checks. Lives only while a session is
/// active, keyed by [`State::session_seq`] so each new session swaps in
/// a stream on its own fresh wake (a signal fired before the stream
/// spins up isn't lost — Notify stores the permit). Keyboard input still
/// flows through [`crate::platform::input_capture`] — see that
/// module's docs for why the subscription path is too laggy for
/// joypad state.
pub fn subscription(state: &State) -> iced::Subscription<Message> {
    let mut subs = Vec::new();
    if let Some(wake) = state.active.as_deref().map(|s| s.wake()) {
        subs.push(iced::Subscription::run_with(
            FrameTag {
                id: state.session_seq,
                wake,
            },
            build_frame_stream,
        ));
    }
    // The scrub bar's prefetch-progress fill is only repainted on redraw,
    // and a paused (or mid-seek) replay fires no `frame_notify` — so the bar
    // would sit frozen while the background prefetcher races ahead. Tick a
    // redraw at ~20 Hz for the duration of the prefetch so it fills live.
    // Playback already redraws at 60 Hz from the frame callback, hence the
    // `is_paused` gate, and the whole thing switches off once prefetch lands.
    let prefetching = state
        .active_as::<replay::ReplaySession>()
        .is_some_and(|r| r.is_paused() && r.prefetch_progress() < r.total_ticks());
    if prefetching {
        subs.push(iced::time::every(std::time::Duration::from_millis(50)).map(|_| Message::UpdateFramebuffer));
    }
    // A live viewer's view change waiting for its frames lets go at most
    // a second later even when none come (the match stalled).
    if state.live.is_some() && state.view_hold.pending() {
        subs.push(iced::time::every(std::time::Duration::from_millis(100)).map(|_| Message::UpdateFramebuffer));
    }
    // A session mid-priming publishes no frames at all — the pair is
    // either not up yet or idling at the ready gate — so its wake never
    // fires and the view would freeze on the frame that installed it.
    // Tick ~30 Hz for the duration so the notice animates and its clock
    // runs; it stops the moment the pair starts producing frames. A
    // failed walk needs no tick: its notice is static, and the boot
    // fired the wake that put it up.
    if state.prime_wait().is_some_and(|w| w.in_progress()) {
        subs.push(iced::time::every(PRIME_WAIT_UI_TICK).map(|_| Message::UpdateFramebuffer));
    }
    // While Esc is held, tick ~30 Hz so the exit overlay's progress
    // bar fills (and the quit fires) even when the emulator isn't
    // producing frame wakes — a paused replay or a mid-reconnect
    // PvP pause. Live sessions redraw at 60 Hz regardless; the tick
    // is only ever load-bearing on the paused paths, and it stops
    // the moment the key comes back up.
    if state.esc_hold.is_some() {
        subs.push(iced::time::every(std::time::Duration::from_millis(33)).map(|_| Message::EscHoldTick));
    }
    iced::Subscription::batch(subs)
}

/// Frame-stream subscription identity. Hashes the install counter
/// ([`State::session_seq`]), so iced keeps one stream alive per
/// session (stable across view rebuilds) and rebuilds it when a new
/// session — with a fresh wake — comes up. The `wake` payload carries
/// the actual handle through to [`build_frame_stream`].
struct FrameTag {
    id: u64,
    wake: std::sync::Arc<tokio::sync::Notify>,
}

/// Paces the frame stream by the window's paints: after a
/// [`Message::UpdateFramebuffer`], the next one waits until the window
/// has drawn ([`frame_painted`], called from the framebuffer's GPU
/// prepare). Windows only paints a window whose message queue is empty,
/// so a session producing frames faster than that (a replay at 2x) must
/// never keep a frame message queued, or the picture freezes while frames
/// pile in. The handler reads the latest frame, so a wake that waits
/// loses nothing, and at normal speed the paint comes long before the
/// next frame, so nothing waits.
///
/// (Before: a timer, at most one message every 16 ms. Windows rounds its
/// short sleeps up to ~15.6 ms, so a frame arriving early waited ~34 ms
/// and the next one replaced it: 1 frame in 9 was never shown. Opening
/// the gate when the message was handled instead of when the window
/// painted kept one message queued at all times at 2x: no paints.)
#[derive(Default)]
struct FrameGate {
    /// A frame message was sent and the window hasn't painted since.
    pending: std::sync::atomic::AtomicBool,
    /// Signalled when it has.
    done: tokio::sync::Notify,
}

static FRAME_GATE: std::sync::LazyLock<FrameGate> = std::sync::LazyLock::new(FrameGate::default);

/// The longest a frame message waits for a paint: a window that isn't
/// painting (minimized, the framebuffer not on screen) still gets its
/// frame messages, which also drive autosave and the match-end checks.
const FRAME_PAINT_WAIT: std::time::Duration = std::time::Duration::from_millis(50);

/// The window drew the session's framebuffer: the frame stream may send
/// the next frame message.
pub(crate) fn frame_painted() {
    if FRAME_GATE.pending.swap(false, std::sync::atomic::Ordering::AcqRel) {
        FRAME_GATE.done.notify_one();
    }
}

impl std::hash::Hash for FrameTag {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        ("session-frame", self.id).hash(h);
    }
}

fn build_frame_stream(tag: &FrameTag) -> impl futures::Stream<Item = Message> {
    use std::sync::atomic::Ordering;
    // A new stream (a new session) starts with nothing waiting.
    FRAME_GATE.pending.store(false, Ordering::Release);
    futures::stream::unfold(tag.wake.clone(), |wake| async move {
        wake.notified().await;
        // Wait for a paint since the last frame message ([`FrameGate`]).
        // A stale `done` permit only loops once more.
        let gate = &*FRAME_GATE;
        let started = std::time::Instant::now();
        while gate.pending.load(Ordering::Acquire) {
            let left = FRAME_PAINT_WAIT.saturating_sub(started.elapsed());
            if left.is_zero() || tokio::time::timeout(left, gate.done.notified()).await.is_err() {
                break;
            }
        }
        gate.pending.store(true, Ordering::Release);
        Some((Message::UpdateFramebuffer, wake))
    })
}

/// How long the cursor has to sit still before the floating
/// controls slide away.
const CONTROLS_HIDE_AFTER: std::time::Duration = std::time::Duration::from_millis(2500);

/// How long Esc must be held down to quit the active session. The
/// countdown chip appears the moment the hold arms — no grace
/// period; it's a compact HUD chip, not a dim, so an Esc tap just
/// flashes it as feedback that the key registered.
const ESC_QUIT_HOLD: std::time::Duration = std::time::Duration::from_secs(3);

/// Convert a tick count (60 Hz GBA frames) into `m:ss` (or `h:mm:ss`
/// past an hour): the scrub bar's wallclock labels and a replay's
/// length in the replays tab.
pub fn format_tick(tick: u32) -> String {
    let total_s = tick / 60;
    let h = total_s / 3600;
    let m = (total_s % 3600) / 60;
    let s = total_s % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// New frames per second on the game screen: the arrival times of the
/// last second's frames.
#[derive(Default)]
pub struct FpsMeter(std::collections::VecDeque<std::time::Instant>);

impl FpsMeter {
    const SPAN: std::time::Duration = std::time::Duration::from_secs(1);

    /// A new frame arrived now.
    pub fn mark(&mut self) {
        let now = std::time::Instant::now();
        self.0.push_back(now);
        while self.0.front().is_some_and(|&t| now - t > Self::SPAN) {
            self.0.pop_front();
        }
    }

    /// Frames in the last second, as of now.
    pub fn per_second(&self) -> usize {
        let now = std::time::Instant::now();
        self.0.iter().filter(|&&t| now - t <= Self::SPAN).count()
    }
}
