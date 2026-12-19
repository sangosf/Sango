//! The Replays tab's state, and the replay data it keeps: a selected
//! replay's preview, builds and HP chart.

use super::*;

#[derive(Default)]
pub struct ReplaysState {
    /// `(family, variant)` pair the replays' local-side must match.
    /// `None` = "All games". Cleared when the corresponding pair
    /// no longer appears in the scanned replays (e.g. user
    /// deleted them).
    /// Filter replays by ROM family (e.g. "bn6"). `None` = "All
    /// games". Intentionally NOT keyed on variant — "BN6" should
    /// pull both Gregar and Falzar replays since the family is
    /// the matchmaking unit.
    pub game_filter: Option<String>,
    /// Recency window the replays' timestamp must fall in.
    pub date_filter: DateFilter,
    /// Free-text search over the replays' metadata. Empty = no
    /// filter. Split on whitespace into terms; a replay matches
    /// when every term appears somewhere in its haystack (see
    /// [`search_haystack`]).
    pub search: String,
    /// When false (the default), replays whose loaded stats say
    /// `is_complete = false` are hidden from the list. Replays
    /// without loaded stats yet are always shown — we only know
    /// they're incomplete once the lazy stats worker reports.
    pub show_incomplete: bool,
    pub selected: Option<std::path::PathBuf>,
    /// Replays to play after the current one, in order. Strictly "what's up
    /// next": [`Message::Watch`] doesn't touch it, and reaching the end of a
    /// playback session pops the front and plays it (see
    /// `App::advance_replay_queue`). Lives here rather than on the App because
    /// this tab is where it's built and shown; the App only drains it.
    pub queue: Vec<std::path::PathBuf>,
    /// The one replay whose HP chart the user has explicitly unmasked in
    /// streamer mode. Held as a path rather than a flag so selecting anything
    /// else re-masks on its own — revealing one match's chip history
    /// shouldn't make the next replay clicked come up bare.
    pub revealed: Option<std::path::PathBuf>,
    /// Cached LoadedSave for the currently-selected replay's local side.
    pub loaded: Option<crate::selection::LoadedSave>,
    /// Cached LoadedSave for the selected replay's remote side. Kept beside
    /// `loaded` so the matchup control can switch the viewer instantly.
    pub opponent_loaded: Option<crate::selection::LoadedSave>,
    /// Which participant currently feeds the read-only save viewer.
    pub viewed_build: BuildSide,
    /// The build view is widened: the save viewer runs under the replay
    /// list as well as the detail, and the list keeps only the height of
    /// the panes beside it. Flipped by the save view's own widen button;
    /// for this run of the app only.
    pub build_wide: bool,
    /// The HP graph pane is hidden and the save view takes its height.
    /// Flipped from the title pane; for this run of the app only.
    pub hp_hidden: bool,
    /// Path the cached `loaded` was built for. Used to invalidate the
    /// cache when the selection changes.
    pub loaded_cache_path: Option<std::path::PathBuf>,
    /// A clicked replay whose [`Effect::LoadPreview`] is still out. The
    /// selection moves to it when its preview lands, so the detail panel
    /// switches in one step, as it did when the load ran inline; a newer
    /// click or a filter change supersedes it.
    pub pending_selection: Option<std::path::PathBuf>,
    /// Recorded tick count of the selected replay, from the same decode
    /// that builds `loaded`. This is what fixes the HP chart's timeline
    /// while its analysis runs (see [`crate::ui::matchup::cook_hp_rounds`]) — the
    /// recording's length is known from the first frame even though its
    /// rounds are not.
    pub loaded_total_ticks: Option<u32>,
    /// Per-replay UI state, keyed by replay path. Entries appear
    /// on first interaction (Selected, the Export page's OpenPage, or
    /// a render's Start) and are pruned on navigation if they hold
    /// no in-flight render.
    pub per: std::collections::HashMap<std::path::PathBuf, PerReplay>,
    /// Export form defaults — these are *global* user preferences
    /// (scale, raw output, mute), not per-replay choices, so they
    /// live outside `per`.
    pub export_settings: ExportSettings,
    /// The replay whose Export page is open in place of the list and
    /// the detail, if any. Left on the replay's detail (Back, Esc), or
    /// when the selection moves elsewhere.
    pub export_page: Option<std::path::PathBuf>,
    /// The Export page's interface state: which of its setting sections
    /// are folded away (all open to start with, for this run of the app
    /// only), whether "Custom" is the picked video size, and the custom
    /// size as typed.
    pub export_closed: std::collections::HashSet<ExportSection>,
    pub export_custom_size: Option<(String, String)>,
    /// The "Skip Custom Screen" times as typed, once one is edited.
    pub export_skip_fields: Option<[String; 3]>,
    /// What the last "Match the replay viewer" couldn't carry into the
    /// export's layout, said under its button until the layout changes.
    pub export_viewer_gaps: Vec<crate::config::ViewerGap>,
    /// Lazy-loaded duration/round/completion stats keyed by replay
    /// path. Populated by the App's background worker after a
    /// scan; sidebar reads it to render the second caption line.
    /// Missing entries just hide that line until the worker fills
    /// them in.
    pub stats: std::collections::HashMap<std::path::PathBuf, crate::library::replays::ReplayStats>,
    /// The tick counts behind `stats`, kept on disk between launches so
    /// a launch reads only the replays added or changed since.
    pub tick_cache: crate::library::replays::TickCache,
    /// Normalized per-round HP charts keyed by replay path, built on
    /// focus from the replay's `.stats` sidecar when one exists (written
    /// at match teardown, or by an earlier focus) and re-simulated
    /// otherwise — see [`Effect::AnalyzeReplay`]. The detail panel draws
    /// its HP pane from this; paths without an entry just don't get one.
    pub hp_charts: std::collections::HashMap<std::path::PathBuf, HpChart>,
    /// Replays with an analysis in flight — presence stops a re-focus
    /// from stacking a second multi-second re-simulation.
    pub hp_pending: std::collections::HashSet<std::path::PathBuf>,
    /// Entrance restarted when a different replay is selected —
    /// the detail panel slides in from the right.
    pub detail_enter: crate::ui::anim::Enter,
    /// Each list row's text, built once per replay and kept until the
    /// scan, the language, the replays folder or the time zone changes — see
    /// [`list::RowTexts`]. Filled from `view`, hence the cell.
    pub(super) row_texts: std::cell::RefCell<list::RowTexts>,
}

/// A replay's match stats, cooked for drawing (see
/// [`crate::ui::matchup::cook_hp_rounds`]). Built once per replay when its
/// [`sango_match::analysis::MatchStats`] arrive.
pub struct HpChart {
    pub rounds: Vec<widgets::CookedHpRound>,
    /// The match-wide HP scale the traces were normalized against — the
    /// chart's hover readout multiplies back through it.
    pub max_hp: f32,
    /// The recording's inter-round boundary ticks, for an export that
    /// wants chapters. Empty on a chart built from a fold still running:
    /// its rounds are a truthful prefix, but sizing an export's round
    /// mask from a prefix would quietly render the last two rounds as
    /// one — see [`ReplaysState::adopt_stats`].
    pub marks: Vec<u32>,
    /// Whether the analysis behind this chart finished. Distinct from
    /// `marks` being empty, which a finished single-round match also is.
    pub complete: bool,
    /// Whether the recording opens on a setup section (bn6 random
    /// battle's pre-round rank/folder phase): its first `marks` entry is
    /// then the setup → round 1 boundary, not an inter-round one, and
    /// the export's sections label/number accordingly. Gated on
    /// `complete` like `marks`.
    pub has_setup: bool,
}

impl HpChart {
    pub(super) fn new(
        stats: &sango_match::analysis::MatchStats,
        loadeds: [Option<&crate::selection::LoadedSave>; 2],
        total_ticks: Option<u32>,
        complete: bool,
    ) -> Self {
        // Resolve each lane through that participant's own ROM/save assets.
        // A side whose build could not be loaded falls back to `???`/no icon;
        // BN1 records no chip events at all.
        let (rounds, max_hp) = crate::ui::matchup::cook_hp_rounds(stats, loadeds, total_ticks);
        Self {
            rounds,
            max_hp,
            marks: if complete { stats.round_marks() } else { vec![] },
            complete,
            has_setup: complete && stats.has_setup(),
        }
    }
}

/// What selecting a replay needed read from disk, loaded off the UI
/// thread for [`Message::PreviewLoaded`].
pub struct ReplayPreview {
    /// Both participants' builds, or why the recording couldn't be read.
    /// `None` when the cached builds still apply.
    pub builds: Option<anyhow::Result<ReplayBuilds>>,
    /// The replay's stats sidecar, when it has one.
    pub stats: Option<sango_match::analysis::MatchStats>,
}

impl std::fmt::Debug for ReplayPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReplayPreview").finish_non_exhaustive()
    }
}

/// Each participant's save-view build of a replay (either can be missing
/// — say, a ROM that isn't in the library), plus the recording's length.
pub struct ReplayBuilds {
    pub local: Option<crate::selection::LoadedSave>,
    pub opponent: Option<crate::selection::LoadedSave>,
    /// Recorded tick count, which fixes the HP chart's timeline while
    /// its analysis runs.
    pub total_ticks: u32,
}
