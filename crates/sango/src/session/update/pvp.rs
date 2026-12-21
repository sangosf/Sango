//! Live-PvP controls: the frame-delay, drawer and modal messages the PvP
//! view emits, what they do to the session state, and the presentation
//! state (setup drawers, telemetry history) they act on.

use super::Effect;
use crate::session::pvp::PvpSession;
use crate::session::{Message as SessionMessage, State};

/// One per-frame snapshot of the live PvP telemetry, retained in a short ring
/// buffer ([`State::metric_history`]) so the persistent PvP panel can draw a
/// sparkline per metric. `round` is `None` between rounds, when no
/// skew/lead/depth reading exists; when present it is `(skew, depth, lead)`.
#[derive(Clone, Copy)]
pub struct MetricSample {
    pub tps: f32,
    pub fps_target: f32,
    /// Latest raw RTT, absent while the link is still coming up or is
    /// temporarily down. Keeping absence distinct from `0 ms` lets the
    /// persistent chart show an honest gap instead of a perfect-looking sample
    /// before the first pong.
    pub ping_ms: Option<u128>,
    pub round: Option<(i32, u32, i32)>,
}

impl MetricSample {
    pub(in crate::session) fn capture(pvp: &PvpSession) -> Self {
        Self {
            tps: pvp.tps(),
            fps_target: pvp.fps_target(),
            // Raw latest ping (not the median) — the sparkline is a live
            // display, so it should track the true per-frame reading and
            // show spikes. The median feeds only the frame-delay suggestion.
            ping_ms: pvp.latency_raw().map(|d| d.as_millis()),
            round: pvp.round_stats().map(|s| (s.skew, s.depth, s.lead)),
        }
    }
}

/// The netgraph of a replay shown as the match its player played (Debug
/// tab), made up frame by frame: what a match at its frame delay would
/// read over the network the conditions tester sets up (a LAN's ping with
/// it off). Kept across frames for what a match carries over: the last
/// ping heard, and how long the other side's inputs have been held up.
#[derive(Default)]
pub struct MadeUpNet {
    /// The last ping heard; a match keeps showing it while nothing comes.
    ping: Option<u128>,
    /// Frames the other side's inputs have been held up (a cut, a
    /// freeze, a lag spike).
    starved: u32,
    /// Held up by a freeze or a spike (they all come in at its end), not
    /// a cut (they never do).
    held: bool,
}

impl MadeUpNet {
    /// The sample for frame `n`, at frame delay `frame_delay`.
    pub(in crate::session) fn sample(&mut self, frame_delay: u32, n: u64) -> MetricSample {
        use sango_net::netsim;
        const FPS: f32 = 59.8261;
        const FRAME_MS: f32 = 1000.0 / FPS;
        // How far a match guesses the other side's inputs before it waits
        // for them (the engine's ceiling).
        const GUESS_CAP: i32 = 24;
        // The same numbers for the same frame, different from one to the
        // next (splitmix64, one stream per salt).
        let roll = |salt: u64| {
            let mut z = n.wrapping_mul(16).wrapping_add(salt).wrapping_add(0x9e37_79b9_7f4a_7c15);
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ (z >> 31)) >> 11) as f32 / (1u64 << 53) as f32
        };
        let c = netsim::conditions();
        let (outage, hold) = netsim::pending();
        let rtt = 1.0
            + roll(0) * 2.0
            + (c.outgoing.delay_ms + c.incoming.delay_ms) as f32
            + roll(1) * c.outgoing.jitter_ms as f32
            + roll(2) * c.incoming.jitter_ms as f32;
        let one_way = (rtt / 2.0 / FRAME_MS).ceil() as i32;
        // A lag spike holds everything for its length, every so often.
        let spiking = c.spike_every_s > 0 && c.spike_ms > 0 && {
            let period = (c.spike_every_s as f32 * 1000.0 / FRAME_MS).max(1.0) as u64;
            ((n % period) as f32 * FRAME_MS) < c.spike_ms as f32
        };
        let blocked = outage.is_some() || hold.is_some() || spiking;
        let mut tps = FPS + (roll(8) - 0.5) * 0.2;
        let (lead, depth) = if blocked {
            // Nothing comes in: the inputs this side waits on pile up,
            // till the guessing stops and the match waits.
            self.starved += 1;
            self.held |= outage.is_none();
            let lead = one_way + self.starved as i32;
            if lead > frame_delay as i32 + GUESS_CAP {
                tps = roll(9) * 6.0;
            }
            (lead.min(frame_delay as i32 + GUESS_CAP), 0)
        } else if self.starved > 0 {
            // They all come in: one deep rollback over what was guessed.
            let behind = one_way + self.starved as i32;
            let depth = (behind - frame_delay as i32).clamp(0, GUESS_CAP) as u32;
            if self.held {
                // Held ones answer late: the ping reads the wait.
                self.ping = Some((rtt + self.starved as f32 * FRAME_MS).round() as u128);
            }
            self.starved = 0;
            self.held = false;
            (one_way, depth)
        } else {
            // A lost datagram's input comes a tick or a burst late (its
            // copies are lost with it).
            let lost = roll(3) * 100.0 < (c.outgoing.loss_pct + c.incoming.loss_pct) as f32;
            let late = if lost { c.outgoing.burst.max(c.incoming.burst).max(1) as i32 } else { 0 };
            let lead = one_way + late;
            // Rolled back when the other side's input turned out
            // otherwise: now and then, as far as the delay doesn't cover.
            let short = (lead - frame_delay as i32).clamp(0, GUESS_CAP) as u32;
            let depth = if lost || roll(4) < 0.35 { short } else { 0 };
            self.ping = Some(rtt.round() as u128);
            (lead, depth)
        };
        // A slow PC (the tester's late frame, slow rollbacks) drops ticks.
        let stall = netsim::stall_for(depth > 0);
        if !stall.is_zero() {
            tps = tps.min(1000.0 / (FRAME_MS + stall.as_secs_f32() * 1000.0));
        }
        let skew = if roll(6) < 0.15 { if roll(7) < 0.5 { -1 } else { 1 } } else { 0 };
        MetricSample {
            tps,
            fps_target: FPS,
            ping_ms: self.ping,
            round: Some((skew, depth, lead)),
        }
    }
}

/// How many frames of telemetry the sparklines retain (~3 s at 60 fps).
pub(in crate::session) const METRIC_HISTORY_LEN: usize = 180;

/// PvP-only presentation state riding alongside the session engine:
/// both sides' fully-loaded selections (rom + parsed save + derived
/// assets) for the in-match setup drawers, plus each drawer's
/// save-view tab/grouping state. Built by
/// [`spawn_pvp`](crate::session::spawn_pvp) and installed into
/// [`State::pvp_panes`] with the session; the loadeds also feed the
/// post-match results card.
pub struct PvpPanes {
    /// Local side's loaded selection — the "my setup" drawer.
    pub local_loaded: Option<crate::selection::LoadedSave>,
    /// Opponent's loaded selection, unless they blinded their setup.
    pub opponent_loaded: Option<crate::selection::LoadedSave>,
    /// Local validation warnings for the opponent's committed save. `None`
    /// means legal. This opaque report is computed from the bytes the match
    /// actually runs, never trusted from a peer flag.
    pub opponent_build_warnings: Option<sango_gamesupport::OpaqueBuildWarnings>,
    /// A build warning remains visible until explicitly dismissed. Replacing
    /// `PvpPanes` for the next match naturally resets it.
    pub build_warning_dismissed: bool,
    /// Whether the warning's exact violation list has been explicitly opened.
    /// Starts collapsed so opponent build details are never shown implicitly.
    pub build_warning_violations_expanded: bool,
    /// The match warning's findings dismissed so far: the two consoles
    /// split ([`PvpSession::console_split`]), the two PCs desynced
    /// ([`PvpSession::desync`]). A finding that turns up after a dismiss
    /// brings the card back.
    pub match_warning_dismissed: [bool; 2],
    /// Current width of each setup drawer (`[self, opponent]`), seeded
    /// from `config.pvp_setup_pane_widths` at match start and moved by
    /// dragging a drawer's inner edge. The App mirrors it back into
    /// config when a drag ends.
    pub pane_widths: [f32; 2],
    /// The drawer edge currently being dragged, `None` at rest.
    pub pane_drag: Option<PaneDrag>,
    /// The match's spectating details, for the corner buttons and the
    /// telemetry bar.
    pub spectate: Option<SpectateInfo>,
    /// The spectators card (link, password) is open.
    pub spectate_details_shown: bool,
    /// Watching a live match: the players' names (P1, P2), for the
    /// drawers' handles; the left drawer is P1's, the right P2's.
    pub viewer_names: Option<[String; 2]>,
}

/// What a player needs to bring spectators to the match.
#[derive(Clone)]
pub struct SpectateInfo {
    /// The match's spectate code (the same on both sides).
    pub code: String,
    /// This player's spectator password for the match.
    pub password: String,
    /// In the public list (neither player said "don't allow").
    pub listed: bool,
    /// The upload's state and spectator count, on the side that uploads
    /// the match.
    pub status: Option<std::sync::Arc<sango_spectate::Status>>,
    /// Where this player's spectator settings go when changed mid-match.
    pub settings: Option<sango_spectate::SettingsSender>,
    /// This player revealed their setup for the match (spectators see it
    /// whatever their settings say).
    pub blind_setup: bool,
    /// The opponent said "don't allow spectators".
    pub remote_hidden: bool,
}

impl SpectateInfo {
    /// The link to this match, as copied: its web page, which opens Sango
    /// on it (and makes an embed where it is posted).
    pub fn link(&self) -> String {
        crate::spectate_link::web_link(&self.code)
    }
}

/// A setup drawer being sized by its inner edge. `anchor_x` is latched
/// on the drag's FIRST move rather than at the press: iced's
/// `mouse_area` press carries no cursor position, so the first move
/// establishes the origin and every move after it is a delta off
/// `start_width` — which keeps the pane from jumping to sit centered
/// under the cursor when the grab lands off the edge's exact pixel.
#[derive(Clone, Copy)]
pub struct PaneDrag {
    /// Which drawer, indexing [`PvpPanes::pane_widths`]: 0 = self
    /// (left edge), 1 = opponent (right).
    pub side: usize,
    /// The drawer's width when the grab started.
    pub start_width: f32,
    /// Window x the drag measures from, `None` until the first move.
    pub anchor_x: Option<f32>,
}

// A LoadedSave is a whole parsed rom + save; a placeholder keeps the
// enclosing app Message (which carries a `Slot<(PvpSession, PvpPanes)>`)
// derivable, same as PreMatchData.
impl std::fmt::Debug for PvpPanes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PvpPanes { .. }")
    }
}

impl PvpPanes {
    /// The drawer's drawn width: [`Self::pane_widths`] rounded to whole
    /// screen pixels. A drag leaves any fraction, and the opponent drawer
    /// docks to the right edge, so its left edge (and everything in it)
    /// would sit between screen pixels; pixel art and the 1-screen-pixel
    /// gaps between pictures then warp (one column doubled, a gap lost).
    pub fn pane_width(&self, side: usize) -> f32 {
        let scale = sango_ui::widgets::pixel_scale();
        let width = match self.pane_widths[side] {
            w if w <= 0.0 => auto_drawer_width(),
            w => w,
        };
        (width * scale).round() / scale
    }

    /// Fresh presentation state for a match: nothing dismissed or
    /// expanded, and the drawers at their remembered `widths`. Clamped on
    /// the way in: the persisted pair predates the current bounds on an
    /// older config, or the window it was sized against is gone.
    pub(in crate::session) fn new(
        local_loaded: crate::selection::LoadedSave,
        opponent_loaded: Option<crate::selection::LoadedSave>,
        opponent_build_warnings: Option<sango_gamesupport::OpaqueBuildWarnings>,
        widths: [f32; 2],
        spectate: SpectateInfo,
    ) -> Self {
        Self {
            local_loaded: Some(local_loaded),
            opponent_loaded,
            opponent_build_warnings,
            build_warning_dismissed: false,
            build_warning_violations_expanded: false,
            match_warning_dismissed: [false; 2],
            pane_widths: widths.map(kept_width),
            pane_drag: None,
            spectate: Some(spectate),
            spectate_details_shown: false,
            viewer_names: None,
        }
    }

    /// A live match's viewer: P1's setup in the left drawer, P2's in the
    /// right (shown as each player lets spectators see it).
    pub(in crate::session) fn for_viewer(
        p1: Option<crate::selection::LoadedSave>,
        p2: Option<crate::selection::LoadedSave>,
        widths: [f32; 2],
        names: [String; 2],
    ) -> Self {
        Self {
            local_loaded: p1,
            opponent_loaded: p2,
            opponent_build_warnings: None,
            build_warning_dismissed: true,
            build_warning_violations_expanded: false,
            match_warning_dismissed: [false; 2],
            pane_widths: widths.map(kept_width),
            pane_drag: None,
            spectate: None,
            spectate_details_shown: false,
            viewer_names: Some(names),
        }
    }
}

/// How wide a PvP setup side pane is allowed to get by dragging its
/// inner edge. The floor keeps the save view's tab strip legible; the
/// ceiling keeps the emulator from being squeezed off a modest window
/// with both drawers out. The resting width is the user's — persisted
/// as `config.pvp_setup_pane_widths` and carried on [`PvpPanes`].
pub(crate) const SETUP_PANE_MIN_WIDTH: f32 = 300.0;

/// A drawer's width as kept: 0 for the window's default
/// ([`auto_drawer_width`]), and so are the old fixed default (420) and
/// the widest (720, what opening a drawer used to set, kept along with a
/// drag of the other one); else the user's, within the drag bounds.
fn kept_width(w: f32) -> f32 {
    if w <= 0.0 || w == 420.0 || w == SETUP_PANE_MAX_WIDTH {
        0.0
    } else {
        w.clamp(SETUP_PANE_MIN_WIDTH, SETUP_PANE_MAX_WIDTH)
    }
}

/// A drawer's default width, for the window it's in: both drawers open
/// leave the middle just the room for the top screen at the largest
/// whole scale that takes no more than about a sixth of the window (1x
/// on a 1920 px window: 256 px), and 24 px either side of it. 1920 px
/// at 125%: 646 each (808 screen px).
fn auto_drawer_width() -> f32 {
    let Some(window) = sango_ui::widgets::window_width_physical() else {
        return SETUP_PANE_MAX_WIDTH;
    };
    const MARGIN: f32 = 48.0;
    let whole = ((window * 0.158 - MARGIN) / 256.0).floor().max(1.0);
    let middle = whole * 256.0 + MARGIN;
    // One screen pixel less: the drawer's outline is measured with it, and
    // its tab, riding the inner edge, was a pixel into the middle.
    ((((window - middle) / 2.0) - 1.0) / sango_ui::widgets::pixel_scale()).max(SETUP_PANE_MIN_WIDTH)
}
pub(crate) const SETUP_PANE_MAX_WIDTH: f32 = 720.0;

/// Messages the PvP view emits. Wrapped as [`SessionMessage::Pvp`] on
/// the way out; inert unless a PvP session is active.
#[derive(Debug, Clone)]
pub enum Message {
    /// The telemetry panel's frame-delay slider moved. Live-sets this
    /// side's local frame delay on the running session and persists it
    /// to config. No peer coordination — it's purely a
    /// local display lag.
    SetFrameDelay(u32),
    /// Open/close the compact frame-delay popover above the persistent
    /// telemetry bar. The charts themselves never collapse.
    ToggleFrameDelayControl,
    /// Open/close the network conditions flyout (the Debug tab's tester).
    ToggleNetSimControl,
    /// The flyout changed a simulated network condition.
    SetNetSim(sango_net::netsim::Conditions),
    /// The flyout's "same both ways" tick.
    NetSimLinked(bool),
    /// Lose every match datagram, both ways, for this many ms.
    NetSimDropFor(u32),
    /// Hold every match datagram, both ways, for this many ms.
    NetSimHoldFor(u32),
    /// Make this PC's next tick this many ms late.
    NetSimLateFrame(u32),
    /// Every simulated condition off, counters cleared.
    NetSimReset,
    /// The telemetry bar was laid out at this height.
    TelemetryResized(f32),
    /// Show the "really disconnect?" modal — the corner tear-down
    /// button while the link is live. Disconnect tears the session
    /// down mid-match (same as Close), so the confirm keeps a stray
    /// click from costing the user a real game.
    OpenDisconnectConfirm,
    /// Dismiss the disconnect confirm without disconnecting (the
    /// Cancel button + the modal backdrop both fire this).
    CloseDisconnectConfirm,
    /// Dismiss the advisory describing invalid committed builds. The match
    /// continues either way; this only removes the warning card.
    DismissBuildWarning,
    /// Explicitly open/close the opponent build's violation list.
    ToggleBuildWarningViolations,
    /// Dismiss the warning that the match's result can't be trusted (the
    /// two consoles split, or the two PCs desynced), for what it shows
    /// now. The match continues either way.
    DismissMatchWarning,
    /// Show/hide the opponent's setup side panel.
    ToggleOpponentPanel,
    /// Show/hide the local player's save-view panel.
    ToggleSelfPanel,
    /// User interacted with the opponent's save-view (tab swap,
    /// folder-group toggle, hover, …).
    OpponentSaveView(std::sync::Arc<dyn sango_gamesupport::SaveEditorMessage>),
    /// Mirror of [`OpponentSaveView`](Self::OpponentSaveView) for the
    /// local panel.
    SelfSaveView(std::sync::Arc<dyn sango_gamesupport::SaveEditorMessage>),
    /// A setup drawer's inner edge was grabbed to resize it. Carries
    /// the side (0 = self, 1 = opponent) and that drawer's width at
    /// the grab, which the drag then works in deltas off.
    StartPaneResize(usize, f32),
    /// Cursor moved during a drawer resize — window x, from the
    /// full-window capture layer that's up for the drag's duration.
    PaneResizeMoved(f32),
    /// Drawer resize finished: button released, or the cursor left the
    /// window mid-drag. The new widths are persisted here.
    EndPaneResize,
    /// Corner button: put the match's spectate link on the clipboard.
    CopySpectateLink,
    /// Corner button: show / hide the spectators card (link, password).
    ToggleSpectateDetails,
    /// Spectators card: put this player's spectator password on the
    /// clipboard.
    CopySpectatePassword,
    /// The cursor left a copy button: its tooltip names it again.
    CopiedSeen,
    /// A press on a card's own plate: kept from the click-away layer
    /// under it.
    Nothing,
}

/// Apply a PvP-view message. Takes the whole session [`State`] because the
/// setup drawers and disconnect/build-warning overlays live beside the slot.
pub(crate) fn update(state: &mut State, msg: Message, lang: &unic_langid::LanguageIdentifier) -> Option<Effect> {
    match msg {
        Message::SetFrameDelay(d) => {
            // A replay shown as a match: only what its bar shows.
            if state.match_look.is_some() {
                state.match_look = Some(d);
                return None;
            }
            // Purely local frame delay — apply straight to the running
            // session, and remember it for the next match.
            if let Some(s) = state.active_as::<PvpSession>() {
                s.set_frame_delay(d);
            }
            return Some(Effect::PersistFrameDelay(d));
        }
        Message::TelemetryResized(h) => {
            state.telemetry_height = h;
        }
        Message::CopySpectateLink => {
            if let Some(info) = state.pvp_panes.as_ref().and_then(|p| p.spectate.as_ref()) {
                let task = iced::clipboard::write(info.link());
                state.copied = Some(crate::session::Copied::SpectateLink);
                return Some(Effect::Task(task));
            }
        }
        Message::CopySpectatePassword => {
            if let Some(info) = state.pvp_panes.as_ref().and_then(|p| p.spectate.as_ref()) {
                let task = iced::clipboard::write(info.password.clone());
                state.copied = Some(crate::session::Copied::SpectatePassword);
                return Some(Effect::Task(task));
            }
        }
        Message::CopiedSeen => {
            state.copied = None;
        }
        Message::Nothing => {}
        Message::ToggleSpectateDetails => {
            if let Some(panes) = state.pvp_panes.as_mut() {
                panes.spectate_details_shown = !panes.spectate_details_shown;
            }
        }
        Message::ToggleFrameDelayControl => {
            if state.active_as::<PvpSession>().is_some() || state.match_look.is_some() {
                state.frame_delay_control.toggle();
                if state.frame_delay_control.shown() {
                    state.net_sim_control.close();
                }
            }
        }
        Message::ToggleNetSimControl => {
            if state.active_as::<PvpSession>().is_some() || state.match_look.is_some() {
                state.net_sim_control.toggle();
                if state.net_sim_control.shown() {
                    state.frame_delay_control.close();
                }
            }
        }
        Message::SetNetSim(c) => {
            let was = sango_net::netsim::conditions();
            if c != was {
                log::info!("netsim: {c:?}");
            }
            sango_net::netsim::set_conditions(c);
        }
        Message::NetSimLinked(on) => {
            state.net_sim_linked = on;
            if on {
                // Linking copies what is sent to what is received.
                let mut c = sango_net::netsim::conditions();
                c.incoming = c.outgoing;
                sango_net::netsim::set_conditions(c);
            }
        }
        Message::NetSimDropFor(ms) => {
            log::info!("netsim: every match datagram lost for {ms} ms");
            sango_net::netsim::drop_for(std::time::Duration::from_millis(ms as u64));
        }
        Message::NetSimHoldFor(ms) => {
            log::info!("netsim: every match datagram held for {ms} ms");
            sango_net::netsim::hold_for(std::time::Duration::from_millis(ms as u64));
        }
        Message::NetSimLateFrame(ms) => {
            log::info!("netsim: next tick {ms} ms late");
            sango_net::netsim::late_frame(std::time::Duration::from_millis(ms as u64));
        }
        Message::NetSimReset => {
            log::info!("netsim: reset");
            sango_net::netsim::reset();
            sango_net::netsim::reset_counts();
        }
        Message::OpenDisconnectConfirm => {
            state.disconnect.open();
        }
        Message::CloseDisconnectConfirm => {
            state.disconnect.close();
        }
        Message::DismissBuildWarning => {
            if let Some(panes) = state.pvp_panes.as_mut() {
                panes.build_warning_dismissed = true;
            }
        }
        Message::DismissMatchWarning => {
            let found = state
                .active_as::<PvpSession>()
                .map(|s| [s.console_split().is_some(), s.desync().is_some()]);
            if let (Some(found), Some(panes)) = (found, state.pvp_panes.as_mut()) {
                for (dismissed, found) in panes.match_warning_dismissed.iter_mut().zip(found) {
                    *dismissed |= found;
                }
            }
        }
        Message::ToggleBuildWarningViolations => {
            if let Some(panes) = state.pvp_panes.as_mut() {
                panes.build_warning_violations_expanded = !panes.build_warning_violations_expanded;
            }
        }
        Message::ToggleOpponentPanel => {
            state.opponent_panel.toggle();
            // A drawer opens at the width it has (its own, or the
            // window's default).
        }
        Message::ToggleSelfPanel => {
            state.self_panel.toggle();
            // A drawer opens at the width it has (its own, or the
            // window's default).
        }
        Message::OpponentSaveView(msg) => {
            // View-local folds only in practice (tab swaps, hovers):
            // the in-match drawers render read-only, so the editor can't
            // mint an edit to stage into this side's loaded save.
            if let Some(panes) = state.pvp_panes.as_mut() {
                if let Some(data) = panes.opponent_loaded.as_mut() {
                    let (task, _) = data.editor.update(lang, data, &*msg);
                    return Some(Effect::Task(
                        task.map(|m| SessionMessage::Pvp(Message::OpponentSaveView(m))),
                    ));
                }
            }
        }
        Message::SelfSaveView(msg) => {
            if let Some(panes) = state.pvp_panes.as_mut() {
                if let Some(data) = panes.local_loaded.as_mut() {
                    let (task, _) = data.editor.update(lang, data, &*msg);
                    return Some(Effect::Task(
                        task.map(|m| SessionMessage::Pvp(Message::SelfSaveView(m))),
                    ));
                }
            }
        }
        Message::StartPaneResize(side, width) => {
            if let Some(panes) = state.pvp_panes.as_mut() {
                panes.pane_drag = Some(PaneDrag {
                    side,
                    start_width: width,
                    anchor_x: None,
                });
            }
        }
        Message::PaneResizeMoved(x) => {
            if let Some(panes) = state.pvp_panes.as_mut() {
                if let Some(drag) = panes.pane_drag.as_mut() {
                    let anchor = *drag.anchor_x.get_or_insert(x);
                    // Each drawer widens as the cursor pulls its inner
                    // edge toward the middle of the window: rightward
                    // for the left drawer, leftward for the right one.
                    let delta = if drag.side == 0 { x - anchor } else { anchor - x };
                    panes.pane_widths[drag.side] =
                        (drag.start_width + delta).clamp(SETUP_PANE_MIN_WIDTH, SETUP_PANE_MAX_WIDTH);
                }
            }
        }
        Message::EndPaneResize => {
            let panes = state.pvp_panes.as_mut()?;
            panes.pane_drag = None;
            return Some(Effect::PersistPaneWidths(panes.pane_widths));
        }
    }
    None
}
