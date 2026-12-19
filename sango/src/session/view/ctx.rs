//! What a session screen is drawn with: the [`Ctx`] the App hands the
//! view, and the clip export's state for the replay bar.

use super::*;

/// Pre-digested view of the watched replay's export job, for the
/// transport bar's clip strip. The job itself lives in the replays
/// tab's per-replay state (the App owns it and its canceller); the
/// session view only renders what it's handed.
#[derive(Clone, Copy)]
pub struct ClipJob<'a> {
    /// The bar's fill, 0 to 1.
    pub fraction: f32,
    /// Every frame is in and the encoders are finishing.
    pub finalizing: bool,
    /// Speed and time left, once they can be told.
    pub rate: Option<crate::tabs::replays::ExportRate>,
    /// Set once the export finished: `Ok` = saved, `Err` = the
    /// failure line.
    pub result: Option<Result<(), &'a crate::tabs::replays::ExportError>>,
    /// Cancel was clicked but the encoder thread hasn't wound down
    /// yet — "Cancelling…" chrome.
    pub cancelling: bool,
}

/// The replay export settings as the clip strip shows them: the scale
/// picker's pick, and the rest (which come from the Render popover)
/// summed up in one line, so a clip's video holds no surprises.
#[derive(Clone, Copy)]
pub struct ClipExport {
    pub scale: crate::ui::widgets::ExportScale,
    pub summary: crate::tabs::replays::ExportSummary,
}

/// Everything a session's view needs from the app, bundled so each
/// kind's entry point stays one argument wide.
#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    pub lang: &'a LanguageIdentifier,
    pub state: &'a State,
    pub fractional_scaling: bool,
    /// Whether the PvP telemetry bar may push the game screen up (see
    /// [`crate::config::Config::netgraph_moves_screen`]).
    pub netgraph_moves_screen: bool,
    /// Omit the netgraph and its frame-delay popover during a match.
    pub hide_netgraph: bool,
    /// The netgraph's network conditions flyout (Debug tab).
    pub net_sim_tester: bool,
    /// The frames-per-second chip in the session's corner.
    pub show_fps: bool,
    pub show_replay_inputs: bool,
    /// The whose-view card shown, and where it was dragged.
    pub show_replay_pov: bool,
    pub replay_pov_place: Option<crate::config::PadPlace>,
    /// How modes with two perspectives present the auxiliary surface.
    /// Read live from config so replay and training switch immediately.
    pub opponent_view: crate::config::OpponentView,
    /// How a DS session's screens are laid out in the pane, for each
    /// configuration. Read live from config, so a change re-lays out an
    /// active session.
    pub ds_displays: crate::config::DsDisplays,
    /// How the presented DS console's picture is rendered (live).
    pub ds_renderer: sango_match::DisplayRenderer,
    /// The replay player's own 3D renderer setting, for its bar's menus
    /// (a replay session's `ds_renderer` is this one).
    pub replay_rendering: crate::config::DsRendering,
    /// Which players' pads the input display shows (player 1, player 2).
    pub replay_input_players: [bool; 2],
    /// Where the replay input display's pads were dragged.
    pub replay_input_pads: [Option<crate::config::PadPlace>; 2],
    /// The input display pads' colors, from the active theme.
    pub pad_colors: crate::replay_inputs::Colors,
    /// Quality mode used by replay exports: `0` is raw output at native
    /// resolution; `1..=10` is lossy at that integer upscale (only raw
    /// or MP4 with a set video size). Owned by the replays tab, but
    /// surfaced in the replay clip strip too.
    pub clip_export: ClipExport,
    pub clip_job: Option<ClipJob<'a>>,
    /// How many replays are waiting behind this one. The queue itself lives
    /// in the replays tab; the transport bar only needs the count, to say so
    /// and to offer the skip. `0` = nothing queued, and the bar shows neither.
    pub queued: usize,
    /// Whether a finished replay starts the next queued one by itself
    /// (config). The bar's autoplay chip shows it, beside the skip.
    pub autoplay_queue: bool,
    pub effect: &'static Effect,
    /// The game is drawn in windows of its own: the main window's game
    /// pane says so instead.
    pub game_elsewhere: bool,
}
