//! Application messages and navigation destinations.

use crate::{netplay, session, tabs};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Play,
    /// Spectator settings, and the matches to watch.
    Spectate,
    Replays,
    /// Look-testing for drawn art (the backdrop's constellations).
    Debug,
    Patches,
    Settings,
}

impl Tab {
    /// What should happen after this tab's click-triggered disk scan.
    /// Play is the explicit "reload my setup" gesture: unlike the other
    /// scanner-backed tabs, it must discard the same-key loaded bundle so
    /// staged save edits and already-decoded ROM/patch assets are rebuilt
    /// from the newly scanned disk state.
    /// Only a click on Play while already on it reloads: coming back to
    /// Play from another tab (Settings, Replays, Patches) keeps the
    /// loaded save as it was, staged edits and the viewer's state with
    /// it, and only re-validates it against the scan.
    pub(super) fn rescan_followup(self, from: Tab) -> Option<RescanFollowup> {
        match self {
            Self::Play if from == Self::Play => Some(RescanFollowup::ForceRebuildLoaded),
            Self::Play => Some(RescanFollowup::Refresh),
            Self::Replays => Some(RescanFollowup::RefreshAndReplayStats),
            Self::Patches => Some(RescanFollowup::Refresh),
            Self::Settings | Self::Debug | Self::Spectate => None,
        }
    }
}

/// Top-level Message. Tab-specific messages live in each tab module
/// and are wrapped here; `dispatch.rs` routes them to the `update_*`
/// methods of the app's feature modules.
#[derive(Debug, Clone)]
pub enum Message {
    Download(super::downloads::Event),
    /// No-op message — used by overlay layers (e.g. the
    /// settings-modal panel itself) to swallow clicks without
    /// triggering any state change.
    NoOp,
    /// Emitted by the `window::frames()` subscription while a UI
    /// animation is mid-flight. Carries no state change — its
    /// only job is to drive another update → view pass so the
    /// animation can sample a fresh `Instant`.
    AnimTick,
    /// A save-row picture build for `game` with `mods` ended;
    /// `finished` is false when it panicked.
    SavePicturesBuilt {
        game: crate::library::rom::GameRef,
        mods: Vec<crate::library::mods::ModKey>,
        finished: bool,
    },
    /// The save editor's preview of a pick, built off the window thread,
    /// landed; [`super::App`] shows it only if it's still the one waited on.
    SavePreviewBuilt(super::preview_load::PreviewToken, super::preview_load::BuiltPreview),
    /// The other SF3 region's editor assets, built ahead, are kept (or
    /// the build ended without them).
    RegionAssetsWarmed,
    TabSelected(Tab),
    /// The top bar's logo was clicked (7 in a row arm the Debug tab
    /// switch).
    LogoClicked,
    /// The screens editor (Settings > Graphics, Interactive mode).
    LayoutEditor(crate::ui::layout_editor::Message),
    /// Debug tab: new random pick of backdrop constellations.
    DebugReroll,
    /// Debug tab: show / hide the constellation gallery (hidden
    /// leaves the backdrop on its own).
    DebugGallery(bool),
    /// Debug tab: show the backdrop alone (true), or the items again.
    DebugBackdropOnly(bool),
    /// Debug tab: a panel frame slider (glow strength / size, border
    /// opacity / width).
    DebugPanelLook(crate::ui::widgets::PanelLook, f32),
    /// Debug tab: all panel frame sliders back to the shipped values.
    DebugPanelLookReset,
    /// Debug tab: a tab glow slider (strength / size).
    DebugTabLook(crate::ui::widgets::TabLook, f32),
    /// Debug tab: both tab glow sliders back to the shipped values.
    DebugTabLookReset,
    /// Debug tab: the save editor's "Ignore editor limits" tick.
    DebugIgnoreLimits(bool),
    /// Debug tab: the netgraph's network conditions flyout.
    DebugNetSim(bool),
    /// Debug tab: the Spectate tab's name hidden behind question marks.
    DebugHideSpectateName(bool),
    /// Debug tab: replays shown as the matches their players played.
    DebugReplayAsMatch(bool),
    /// Debug tab: a replay's inputs played as this side's in matches.
    DebugPlayback(super::debug_playback::Msg),
    /// Debug tab: log the window's redraws each second.
    DebugFrameMeter(bool),
    /// Debug tab: log what the window does after a save, version or
    /// region pick (`sango_ui::widgets::switch_trace_on`).
    DebugSwitchTrace(bool),
    /// Debug tab: cap animation and drag redraws a second (0: none).
    DebugFrameCap(u32),
    /// Debug tab: a spectator snapshot every 10 s (`pvp::SNAPSHOT_TEST`).
    DebugSnapshotTest(bool),
    /// Debug tab: forget every package's README / changes popup state
    /// (seen versions and "Don't show again").
    DebugResetPackageNotes,
    /// Debug tab: show the picked Mod's popup now, as an update
    /// (`true`: its CHANGELOG) or as a first pick (its README).
    DebugPackageNote(bool),
    /// Debug tab: About shows a made-up update ([`crate::updater::fake_release`]).
    DebugFakeUpdate(bool),
    /// Debug tab: show the update pop-up now, with the made-up update.
    DebugUpdateNote,
    /// The update pop-up's buttons.
    UpdateNote(super::update_note::UpdateNoteMessage),
    /// Debug tab: single-player run-ahead, 0 to
    /// [`RUN_AHEAD_MAX`](sango_session::singleplayer::RUN_AHEAD_MAX)
    /// frames. Not saved: off at every launch.
    DebugRunAhead(u8),
    /// Debug tab: what fills a gap in the sound
    /// ([`GapMode`](sango_session::audio::edges::GapMode)). Not saved.
    DebugGapMode(u8),
    /// Debug tab: how deep the netgraph shows every rollback (0 = as it is).
    DebugShownDepth(u8),
    /// Debug tab: record what goes to the speakers; unticking writes
    /// the file.
    DebugRecordSound(bool),
    Play(tabs::play::Message),
    Spectate(tabs::spectate::Message),
    /// A sango:// link clicked while this Sango is open: watch that match.
    OpenSpectateLink(String),
    /// A sango://play/<link code> link clicked while this Sango is open:
    /// search with that link code.
    OpenPlayLink(String),
    /// Spectating's 250 ms tick: open a joined match's session, bring a
    /// new live session up to the live edge.
    LiveTick,
    /// The public list of matches arrived (or couldn't be fetched).
    SpectateList(Result<Vec<sango_spectate::proto::LiveMatch>, String>),
    /// The Spectate list's Noise portraits and HP box / Noise Gauge
    /// art, read from an SF3 cart.
    SpectatePortraits(
        Option<Vec<Option<(u32, u32, Vec<u8>)>>>,
        Option<std::sync::Arc<sango_library::game::SpectateHud>>,
    ),
    Patches(tabs::patches::Message),
    /// The picked package's README / changes popup.
    PackageNote(super::package_notes::NoteMessage),
    Replays(tabs::replays::Message),
    Settings(tabs::settings::Message),
    Welcome(tabs::welcome::Message),
    Session(session::Message),
    Netplay(netplay::Delivery),
    /// A launch owns the session and its workers until it is installed or
    /// discarded. The handoff ticket rejects results from a lobby already
    /// left. The once-taken slot lets iced clone messages without cloning a
    /// session.
    /// A Mods & Patches pick's build check, run off the window thread
    /// (see `App::update_loadout`). `revert`: for a reorder taken at
    /// once, the stack to go back to if it doesn't build.
    StackChecked {
        seq: u64,
        game: crate::library::rom::GameRef,
        pick: Box<tabs::play::loadout_strip::Message>,
        revert: Option<Vec<crate::library::mods::ModKey>>,
        result: std::sync::Arc<std::sync::Mutex<Option<Result<(), crate::library::mods::Error>>>>,
    },
    PvpSessionBuilt(
        netplay::HandoffTicket,
        std::sync::Arc<std::sync::Mutex<Option<anyhow::Result<session::Launch>>>>,
    ),
    /// 1 Hz tick: refresh Discord rich-presence + drain any
    /// Discord-initiated join secret into the play link-code
    /// field.
    DiscordTick,
    /// Raw window event (open, resize, move, etc.). Filtered in the
    /// handler — only Opened / Resized / Moved trigger anything.
    Window(iced::window::Id, iced::window::Event),
    /// Result of an `iced::window::get_maximized` task spawned
    /// after a Resized event. Carries the resize-time size so the
    /// handler can decide whether to persist it (only if the
    /// window isn't maximized).
    WindowMaximizedQueried {
        size: iced::Size,
        maximized: bool,
    },
    /// Result of the `iced::window::scale_factor` query spawned when
    /// the window opens — the monitor's DPI scale, which the handler
    /// turns into the window's max size.
    WindowScaleQueried {
        id: iced::window::Id,
        scale: f32,
    },
    /// Request an orderly application exit. Fired by both the fullscreen top
    /// bar and the intercepted OS `CloseRequested` event.
    Quit,
    /// PvP's bounded close handshake finished; the runtime may now exit.
    Exit,
    /// F11 or Alt+Enter in a game window of its own.
    GameWindowFullscreen(iced::window::Id),
    /// Fired when a backgrounded `Catalog::rescan` task completes.
    /// `followup` tells the handler which post-scan work to do —
    /// most paths just want `Refresh` (re-validate `self.loaded`),
    /// a rescan with the Replays tab on screen also warms the stats
    /// cache, and the save-delete handler asks for a fresh "first
    /// save" pick now that the scan results are in.
    Rescanned(RescanFollowup, bool),
    /// A look at the ROMs or saves folder every couple of seconds, on
    /// the welcome screen's ROMs and Saves pages and the Play tab: new
    /// or removed files are picked up without a Rescan.
    AutoScan,
    /// That look finished: whether it worked, and whether it looked at
    /// the ROMs.
    AutoScanned(bool, bool),
    /// Time for the 15-minute look at a URL mod list.
    RefreshModList,
    /// That look finished.
    ModListRefreshed,
    RomCheckFinished(std::path::PathBuf, bool),
}

#[derive(Debug)]
pub(super) enum RomAction {
    Dispatch(Box<Message>),
    SinglePlayer,
    Training,
    StartMatch,
    WatchReplay(std::path::PathBuf),
    JoinSpectate { code: String, password: String },
    OpenLivePlayback,
}

/// Per-call-site cue for `Message::Rescanned`. Lets one handler
/// arm cover every rescan we kick off without dispatching a
/// distinct Message variant per call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RescanFollowup {
    /// The startup scan's first stage — roms, saves and patches, the
    /// only scanners the play tab reads. Resolves the saved selection
    /// now that there is something to resolve it against. The play and
    /// patches tabs say "scanning…" until it lands.
    Boot,
    /// The startup scan's second stage — the replay index. Flips
    /// `replays_scanned` and warms the stats cache.
    BootReplays,
    /// The welcome screen's explicit rescan rereads the ROM contents.
    Welcome,
    /// Changing the data folder rechecks readiness against the new library.
    DataFolder,
    /// A patch a replay was waiting on just installed — start playback
    /// now that the scan can see it.
    RetryPendingWatch,
    /// Just re-validate `self.loaded` against the fresh scan.
    Refresh,
    /// Refresh + warm the replays-tab stats cache (used when a
    /// rescan runs with the Replays tab on screen, and after a PvP
    /// session closes).
    RefreshAndReplayStats,
    /// Refresh + if `local_save` is `None`, auto-pick the first
    /// remaining save for the local game. Used by the save-delete
    /// handler so the picker doesn't strand on an empty selection.
    RefreshAndPickFirstSave,
    /// Drop `self.loaded` first so `refresh_loaded` rebuilds it
    /// from scratch (bypassing the same-key dedupe). Used after a
    /// single-player session writes back to its SRAM, and when Play
    /// is clicked to explicitly reload the selected save, ROM and
    /// patch from the freshly scanned disk state.
    ForceRebuildLoaded,
}
