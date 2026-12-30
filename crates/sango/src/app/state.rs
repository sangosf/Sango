//! The [`App`]'s state, and the small types and constants it keeps.

use super::*;

pub struct App {
    pub(super) config: config::Config,
    /// Background thread that owns the actual config-file writes; see
    /// [`config::Writer`]. `persist_config` queues snapshots on it.
    pub(super) config_writer: config::Writer,
    pub(super) tab: Tab,
    pub(super) scanners: Catalog,
    /// Used to bind each installed session's audio stream
    /// without owning the audio backend. The CPAL Backend lives in
    /// `_audio_backend` so the underlying stream keeps playing.
    pub(super) audio_binder: audio::LateBinder,
    /// Owns the CPAL stream and its recovery supervisor. The backend
    /// internally follows default-device/config changes, reconnects
    /// after stream failures, and retries while no device is present.
    pub(super) _audio_backend: Option<audio::cpal::Backend>,

    /// Owned game+save+assets for the current selection. Rebuilt only
    /// when game or save changes; per-frame view() borrows it. This is
    /// also what booting and readying up run on — a netplay-only game
    /// loads through the shared empty editor like everyone else.
    pub(super) loaded: Option<selection::LoadedSave>,
    /// The Sango Mod and Patches `loaded` was built with.
    pub(super) loaded_mods: Vec<crate::library::mods::ModKey>,
    /// The preview of the current pick being built off the window
    /// thread, while `loaded` still holds the earlier one.
    pub(super) preview_loads: preview_load::PreviewLoads,

    /// The local loadout (family / game / save + patch overlay) —
    /// App-level so the lobby settings-resend sees every change the
    /// Play tab's selector makes.
    pub(super) loadout: sango_library::loadout::Selection,
    pub(super) play: tabs::play::State,
    pub(super) replays: ReplaysState,
    pub(super) replay_controller: replay_controller::Controller,
    pub(super) patches: PatchesState,
    pub(super) settings: tabs::settings::State,
    /// Debug tab: constellation gallery shown over the backdrop.
    pub(super) debug_gallery: bool,
    /// Debug tab: the backdrop alone (under the top bar), its items
    /// hidden until a click or Esc. Not kept across tab switches.
    pub(super) debug_backdrop_only: bool,
    /// Debug tab: a replay's inputs played as this side's in matches.
    pub(super) debug_playback: super::debug_playback::DebugPlayback,
    /// The screens editor, over the whole window while it is open.
    pub(super) layout_editor: Option<crate::ui::layout_editor::EditorUi>,
    /// Top-bar logo clicks in a row (each within [`LOGO_CLICK_GAP`] of
    /// the last); 7 arm the Debug tab switch.
    pub(super) logo_clicks: (u8, Option<std::time::Instant>),
    pub(super) spectate: tabs::spectate::State,
    /// A match being joined from the Spectate tab, until its session opens.
    pub(super) pending_watch: Option<spectate::PendingWatch>,
    /// The live session's snapshot follow-up, while one is spectated.
    pub(super) live_follow: Option<spectate::LiveFollow>,
    /// The Spectate list's Noise portraits are being read from a cart.
    pub(super) spectate_portraits_loading: bool,
    /// The public list's matches still being played, as last fetched,
    /// and the ones seen on the Spectate tab: one not seen puts the
    /// tab's dot up (see [`Self::spectate_badge`]).
    pub(super) live_match_ids: std::collections::HashSet<String>,
    pub(super) live_matches_seen: std::collections::HashSet<String>,
    /// A sango://play/<link code> link's search, waiting for the library
    /// scan (the code is already in the Play tab's field).
    pub(super) pending_play_link: bool,
    /// That search waits for the pick's save, still being built
    /// ([`App::update`] tries it again once the build is done with).
    pub(super) play_link_waits_on_preview: bool,
    /// A family switch whose save is still being built (US and Japanese
    /// SF3 share saves): its entrance plays when the save lands, with
    /// the save view's own, so the pane doesn't rise twice.
    pub(super) family_enter_waits_on_preview: bool,
    /// The game and Mod and Patches whose save-row pictures are being
    /// built off the UI thread, so each is started once
    /// ([`App::sync_save_pictures`]).
    pub(super) save_pictures_building: Option<(crate::library::rom::GameRef, Vec<crate::library::mods::ModKey>)>,
    /// The other SF3 region's version and stack whose editor assets are
    /// being built ahead ([`App::warm_region_counterpart`]).
    pub(super) region_warm: Option<(crate::library::rom::GameRef, Vec<crate::library::mods::ModKey>)>,
    pub(super) startup_watch_link: Option<String>,
    pub(super) rom_actions: Vec<RomAction>,
    pub(super) welcome: tabs::welcome::State,
    pub(super) netplay: netplay::State,

    /// Owns the active runtime and its presentation, including post-match results.
    pub(super) session: session::State,

    /// Discord rich-presence client (background tokio task auto-
    /// reconnects). Activity is pushed once per second via the
    /// `DiscordTick` subscription, plus on session start/end.
    pub(super) discord: discord::Client,
    /// Wall-clock when the current session was first observed
    /// active — used as the `start_time` for the
    /// `make_single_player_activity` / `make_in_progress_activity`
    /// timestamps. Reset to `None` when the session ends.
    pub(super) session_started_at: Option<std::time::SystemTime>,
    /// The 15-minute look at a URL mod list (see
    /// [`Self::refresh_mod_list`]) is running.
    pub(super) mod_list_refresh_in_flight: bool,
    /// Counts Mods & Patches picks, so the answer of a build check that a
    /// newer pick replaced is dropped (see `App::update_loadout`).
    pub(super) stack_check_seq: u64,
    pub(super) downloads: downloads::Coordinator,
    /// Updates of downloaded packages started this run (see
    /// [`Self::start_package_updates`]). One leaves when its version is
    /// picked in place of the old one, or its download fails.
    pub(super) package_updates: Vec<crate::library::mods::Update>,
    /// Self-updater. Polls GitHub every 30 min, streams the
    /// platform installer into the cache dir, and on the
    /// `finish_update` call (or next launch) hands off to the
    /// installer. UI lives in Settings → About; toggle is in
    /// Settings → Network.
    pub(super) updater: updater::Updater,
    /// Number of in-flight `rescan_off_thread` tasks. Gates the
    /// automatic rescan trigger (tab entry) so it doesn't stack
    /// workers, and the welcome screen's rescan button. A counter
    /// (not a bool) because rescans can overlap
    /// (e.g. a Rescan pressed while an automatic one runs).
    pub(super) rescans_in_flight: u32,
    /// The welcome screen's automatic folder look is running (see
    /// [`Self::auto_scan`]). Kept apart from `rescans_in_flight` so it
    /// never grays out Next or Rescan.
    pub(super) auto_scan_in_flight: bool,
    /// State of the initial library read for the current data folder,
    /// or of a check that failed to produce a fresh ROM result.
    pub(super) library_scan: LibraryScan,
    /// Same, for the startup scan's second stage — the replay index,
    /// which only the replays tab waits on.
    pub(super) replays_scanned: bool,
    /// The replay index landed while the first launch screen (or the
    /// ROMs page) was up, so its numbers weren't read: they are once
    /// the main screen comes (see [`App::resume_after_setup`]).
    pub(super) replay_stats_after_setup: bool,
    /// Entrance glide played on freshly-swapped content whenever
    /// the [`screen_key`] changes (tab switch, welcome → main,
    /// session start/end). Restarted at 0 → 1 on each trigger;
    /// `view` draws the new screen a few px off its rest position
    /// and slides it in, so the swap reads as the new screen
    /// arriving rather than a hard cut. (A fade was tried first,
    /// but without subtree opacity it has to blank to the
    /// background color for a frame — worse than the cut.)
    ///
    /// [`screen_key`]: App::screen_key
    pub(super) screen_enter: anim::Enter,
    /// What the current `screen_enter` moves and which way — see
    /// [`EnterScope`].
    pub(super) screen_enter_scope: EnterScope,
    /// Two-phase swap between the Play tab's bottom bands (link-code
    /// strip ↔ lobby) — mirrors [`App::lobby_on_screen`], synced after
    /// every update. Runs two transition lengths with a linear ramp:
    /// the view spends the first half sinking + dissolving the
    /// outgoing band into the page surface and the second half
    /// rising + condensing the incoming one out of it, so the swap
    /// reads as the code strip turning into the lobby and back.
    pub(super) lobby_swap: anim::Transition,
    /// The lobby's last live (phase, lobby) pair, frozen on the
    /// frame the lobby leaves the screen. The exiting half of the
    /// band swap renders from this so the verdict (e.g. the failure
    /// banner being dismissed) holds steady through the dissolve
    /// instead of flashing to the idle handshake line.
    pub(super) lobby_exit_snapshot: Option<(netplay::Phase, netplay::LobbyState, netplay::ReadyView)>,
    /// A picked package's README or changes, over the Play tab.
    pub(super) package_note: Option<package_notes::Note>,
    /// The update pop-up, while up or fading out.
    pub(super) update_note: Option<update_note::UpdateNote>,
    /// The version the update pop-up last came up for: once a launch.
    pub(super) update_offered: Option<semver::Version>,
    /// Set while an application quit waits for PvP's bounded `Goodbye` send.
    /// Repeated close requests during that short window are ignored.
    pub(super) exit_pending: bool,
    /// The main window.
    pub(super) main_window: iced::window::Id,
    /// The game's own windows (see [`game_window`]).
    pub(super) game_windows: game_window::State,
}

/// See [`App::screen_enter_scope`].
#[derive(Clone, Copy, PartialEq)]
pub(super) enum EnterScope {
    /// Top-level tab switch: the whole tab body slides in
    /// horizontally while the top bar stays planted. `dx` is the
    /// starting offset — positive enters from the right (moving
    /// forward in nav order), negative from the left (moving
    /// back).
    Body { dx: f32 },
    /// Welcome/session swaps: the whole window glides into place
    /// vertically. `dy` is the starting offset — positive rises in
    /// from below (the default), negative descends from above
    /// (closing a session, so the return to the menu reads as
    /// stepping back down rather than climbing further).
    Root { dy: f32 },
}

/// Longest pause between two top-bar logo clicks that still counts them
/// in a row (the Debug tab switch takes 7).
pub(super) const LOGO_CLICK_GAP: std::time::Duration = std::time::Duration::from_millis(1500);

/// How far a pane starts off-position when sliding in.
pub(super) const PANE_SLIDE: f32 = 28.0;

/// How far the whole window starts off-position on a Root enter.
pub(super) const ROOT_SLIDE: f32 = 10.0;

/// How often a URL mod list is looked at again: soon enough to notice
/// a new package within the hour, rarely enough not to hammer the host.
pub(super) const MOD_LIST_REFRESH: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// Identity of what `view` is fundamentally showing. Computed
/// before and after every `update` dispatch; a change means the
/// screen got swapped wholesale and triggers [`App::screen_enter`].
/// (Settings sections and save-view sub-tabs animate themselves —
/// their entrances live in their own state.)
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ScreenKey {
    Welcome,
    Session,
    /// The post-match results card (no session active, but
    /// `session.results` is set).
    Results,
    Tabs(Tab),
}

impl ScreenKey {
    /// Whether an `update` dispatch opened Settings: the tab came up, or
    /// the settings window over a session did. `window` is whether that
    /// one was open before the dispatch and after it. The screens editor,
    /// opened over the tab, leaves it open.
    pub(super) fn opens_settings(before: Self, after: Self, window: (bool, bool)) -> bool {
        match after {
            Self::Tabs(Tab::Settings) => before != after,
            Self::Session => window == (false, true),
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LibraryScan {
    Pending,
    Complete,
    Failed,
}

impl LibraryScan {
    /// During the initial scan, a configured install keeps the normal
    /// loading view. Only a completed check can send it to ROM setup.
    pub(super) fn shows_welcome(self, first_launch: bool, roms_ready: bool) -> bool {
        first_launch || (self != Self::Pending && !roms_ready)
    }
}

/// What Sango was started with from the command line, for [`App::new`].
#[derive(Clone, Debug, Default)]
pub struct LaunchArgs {
    /// `Join <link code>` (or a Discord join routed the same way):
    /// filled in on the Play tab.
    pub link_code: Option<String>,
    /// A `sango://spectate/<code>` link: the Spectate tab opens with it.
    pub spectate_code: Option<String>,
    /// A `sango://play/<link code>` link: filled in, and searched with
    /// once the library is scanned.
    pub play_link: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::{LibraryScan, RescanFollowup, ScreenKey, Tab};

    #[test]
    fn settings_opens_as_a_tab_or_over_a_session() {
        let tab = ScreenKey::Tabs;
        let opens = ScreenKey::opens_settings;
        assert!(opens(tab(Tab::Play), tab(Tab::Settings), (false, false)));
        assert!(opens(ScreenKey::Session, tab(Tab::Settings), (true, false)));
        assert!(opens(ScreenKey::Session, ScreenKey::Session, (false, true)));
        // Already open, or not open at all.
        assert!(!opens(tab(Tab::Settings), tab(Tab::Settings), (false, false)));
        assert!(!opens(ScreenKey::Session, ScreenKey::Session, (true, true)));
        assert!(!opens(ScreenKey::Session, ScreenKey::Session, (true, false)));
        assert!(!opens(tab(Tab::Settings), tab(Tab::Play), (false, false)));
    }

    #[test]
    fn configured_startup_only_shows_welcome_after_an_incomplete_scan() {
        assert!(!LibraryScan::Pending.shows_welcome(false, false));
        assert!(!LibraryScan::Complete.shows_welcome(false, true));
        assert!(LibraryScan::Complete.shows_welcome(false, false));
        assert!(LibraryScan::Failed.shows_welcome(false, false));
        assert!(LibraryScan::Pending.shows_welcome(true, false));
        assert!(LibraryScan::Complete.shows_welcome(true, true));
    }

    #[test]
    fn clicking_play_forces_the_loaded_selection_to_be_rebuilt() {
        assert_eq!(Tab::Play.rescan_followup(Tab::Play), Some(RescanFollowup::ForceRebuildLoaded));
        // Coming back from another tab keeps the loaded save.
        assert_eq!(Tab::Play.rescan_followup(Tab::Settings), Some(RescanFollowup::Refresh));
        assert_eq!(Tab::Play.rescan_followup(Tab::Replays), Some(RescanFollowup::Refresh));
        assert_eq!(Tab::Patches.rescan_followup(Tab::Play), Some(RescanFollowup::Refresh));
        assert_eq!(Tab::Settings.rescan_followup(Tab::Play), None);
    }
}
