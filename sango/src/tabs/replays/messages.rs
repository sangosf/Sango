//! The Replays tab's [`Message`]s, and the [`Effect`]s it hands the App.

use super::*;

#[derive(Debug, Clone)]
pub enum Message {
    /// Picked a game from the Game filter dropdown. `None` =
    /// "All games".
    /// `None` = "all games"; otherwise the ROM family (e.g. "bn6").
    GameFilterSelected(Option<String>),
    /// Picked a recency window from the Date filter dropdown.
    DateFilterSelected(DateFilter),
    /// Typed in the search text input. Empty = no filter;
    /// otherwise whitespace-separated terms, ANDed, each matched
    /// case-insensitively against the replay's metadata (nicknames,
    /// link code, game, patch, date, file path) — see
    /// [`search_haystack`].
    SearchChanged(String),
    /// The title pane's HP graph toggle: hide the graph (the save view
    /// takes its room) or bring it back.
    ToggleHpGraph,
    /// User toggled the "show incomplete" checkbox in the top
    /// filter row. Off by default — incomplete replays (the
    /// recorded stream didn't reach `END_OF_REPLAY`) are hidden
    /// from the list so the default view shows finished matches
    /// only.
    ShowIncompleteToggled(bool),
    Selected(std::path::PathBuf),
    /// An [`Effect::LoadPreview`] finished: what selecting the replay
    /// needed from disk. The once-taken slot lets iced clone messages
    /// without cloning the loaded saves.
    PreviewLoaded(
        std::path::PathBuf,
        std::sync::Arc<std::sync::Mutex<Option<ReplayPreview>>>,
    ),
    /// Select which replay participant's embedded build is shown in the
    /// save viewer. The You/Opponent cards act as the two-choice control.
    BuildSelected(BuildSide),
    /// Unmask the selected replay's HP chart, which streamer mode otherwise
    /// replaces with a placeholder.
    RevealChart,
    /// Append a replay to the playback queue (the detail panel's Queue
    /// button). The same replay can be queued more than once.
    Enqueue(std::path::PathBuf),
    /// Drop one entry from the queue — the ✕ on its row. By position, not
    /// path: the same replay can appear more than once, and removing one
    /// copy shouldn't take its twin with it.
    Dequeue(usize),
    /// Empty the queue outright.
    ClearQueue,
    /// Start the queue now: pops the front and watches it, rather than
    /// waiting for a currently-playing replay to run out.
    PlayQueue,
    /// Reveal the replay file in the OS file manager, selected.
    RevealReplay(std::path::PathBuf),
    Watch(std::path::PathBuf),
    /// Stop the package download a Watch click started.
    CancelDownload(crate::library::download::VersionKey),
    /// Export-panel interactions (form, render lifecycle, round
    /// mask), folded under one variant — see [`ExportMessage`] and
    /// [`ReplaysState::update_export`].
    Export(ExportMessage),
    /// Lazy-load result from `replays::TickCache::stats`. The App
    /// kicks one worker per missing path post-scan; each result
    /// arrives as one of these messages and lands in
    /// [`ReplaysState::stats`].
    StatsLoaded(std::path::PathBuf, crate::library::replays::ReplayStats),
    /// An [`Effect::AnalyzeReplay`] re-simulation reporting a throttled
    /// partial result, rendered as a live chart that draws itself in
    /// while the analysis runs.
    HpStatsPartial(std::path::PathBuf, sango_match::analysis::MatchStats),
    /// An [`Effect::AnalyzeReplay`] re-simulation finished. `None` =
    /// analysis failed (missing ROM, undecodable) — clears the pending
    /// marker so a later re-focus can retry (e.g. after the user
    /// installs the ROM).
    HpStatsLoaded(std::path::PathBuf, Option<sango_match::analysis::MatchStats>),
    SaveEditor(BuildSide, std::sync::Arc<dyn sango_gamesupport::SaveEditorMessage>),
    /// Used by Tasks that need a Message to return but want no
    /// state mutation. Currently: the user dismissed the Save As
    /// file dialog without picking a path — the export form should
    /// stay open and untouched.
    NoOp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BuildSide {
    #[default]
    You,
    Opponent,
}

/// Side-effects the tab can't perform itself (because they touch
/// the file system, clipboard, session host, or async runtime).
/// `ReplaysState::update` returns at most one of these per
/// dispatch; the App handler interprets it.
#[derive(Debug)]
pub enum Effect {
    /// `open::that(_)` — folder or rendered video.
    OpenPath(std::path::PathBuf),
    /// The export's 3D renderer changed: remember it in the config.
    PersistExportRendering(crate::config::DsRendering),
    /// The export's video size or screen arrangement changed: likewise.
    PersistExportLayout(crate::config::ReplayExportLayout),
    /// The export's input display pick changed (on or off, and whose
    /// pads): likewise.
    PersistExportInputs(bool, [bool; 2]),
    /// The export's custom screen speed-up was turned on or off: likewise.
    PersistExportCustomSpeedup(bool),
    /// The export's "Remove battle music" was turned on or off: likewise.
    PersistExportNoBattleMusic(bool),
    PersistExportAdvanced(bool),
    /// "Reset to defaults": every export setting at once.
    PersistExportAll(ExportSettings),
    PersistExportPov(bool),
    PersistExportOverlay([Option<config::PadPlace>; 2], Option<config::PadPlace>),
    /// "Fit to screens": the layout with its new size, and the overlay
    /// places moved with the screens.
    PersistExportFit(config::ReplayExportLayout, [Option<config::PadPlace>; 2], Option<config::PadPlace>),
    PersistExportSkipCustom(config::SkipCustomScreen),
    /// The sound picked for two-console videos changed: likewise.
    PersistExportAudio(crate::replay_render::ExportAudio),
    /// The export's output scale (or raw-or-MP4 format) changed: likewise.
    PersistExportScale(u8),
    /// The export's MP4 quality, encode speed or colour changed: likewise.
    PersistExportEncoding(crate::replay_render::Encoding),
    /// Reveal in the OS file manager with the file selected.
    RevealPath(std::path::PathBuf),
    /// User clicked Watch on a replay; App spawns the playback
    /// session and stuffs it into `session.active`.
    Watch(std::path::PathBuf),
    /// Stop the package download a Watch click started.
    CancelDownload(crate::library::download::VersionKey),
    /// Read what selecting a replay needs off the UI thread — its stats
    /// sidecar, and, unless `builds` is false because the cached ones
    /// still apply, both participants' builds — and post it back as
    /// [`Message::PreviewLoaded`].
    LoadPreview { replay: std::path::PathBuf, builds: bool },
    /// A focused replay has no stats sidecar — App spawns
    /// `replays::compute_and_cache_match_stats` on a blocking worker
    /// and posts the result back as [`Message::HpStatsLoaded`].
    AnalyzeReplay(std::path::PathBuf),
    /// Copy plain text to the clipboard.
    CopyText(String),
    /// Copy HTML to the clipboard with a plain-text alternative.
    CopyHtml { text: String, html: String },
    /// Copy a raster image to the clipboard.
    CopyImage(image::RgbaImage),
    /// Open the native Save-File dialog for the given replay's
    /// rendered video. App picks a path async and dispatches
    /// `Message::ExportStart`, carrying `settings` (the form as it was
    /// when Save As was clicked) on to it. Their scale selects the
    /// default extension/filter: .mkv for raw RGB24 + PCM, .mp4 for
    /// scaled exports.
    OpenExportSaveDialog {
        replay: std::path::PathBuf,
        settings: ExportSettings,
    },
    /// User confirmed an export. App decodes the replay, resolves
    /// hooks + ROMs, spawns the [`crate::replay_render`] job,
    /// and streams `Message::ExportProgress` / `ExportFinished`
    /// back into this module. `clip` is the player's marked span
    /// (`None` = whole replay, gated by `rounds`; the spawn builds
    /// the degenerate all-of-it clip itself, and `round_marks` is
    /// where it cuts the chapters).
    StartExport {
        replay: std::path::PathBuf,
        output: std::path::PathBuf,
        settings: ExportSettings,
        rounds: Vec<bool>,
        round_marks: Vec<u32>,
        /// Whether the first mark interval is the recording's setup
        /// section rather than round 1 — shifts the chapter titles
        /// (see [`HpChart::has_setup`]).
        has_setup: bool,
        clip: Option<crate::replay_render::Clip>,
        /// Render the opposite seat's perspective: the player's swap
        /// toggle as it stood when the clip export started, or the
        /// Export page's Perspective pick for a whole-replay export.
        swap_sides: bool,
        /// The job's canceller, which this tab keeps for its Cancel
        /// button.
        canceller: crate::replay_render::Canceller,
    },
    /// Task returned from the save view's `ui.update`. Generic Task
    /// pipe so save_editor-internal side effects (currently just
    /// the scroll-to-top snap on tab changes) flow through here
    /// without per-feature Effect variants.
    SaveEditorTask(iced::Task<Message>),
}
