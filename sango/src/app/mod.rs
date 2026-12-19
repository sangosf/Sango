//! Desktop application state, initialization, and subscriptions.
//!
//! [`message`] defines the event vocabulary and navigation destinations.
//! [`dispatch`] routes events and coordinates screen transitions;
//! feature modules own their actions and effects; [`view`] renders the shell.
//! The host wires these methods into `iced::application` in `main.rs`.

use crate::library::Catalog;
use crate::platform::audio;
use crate::ui::anim;
use crate::{config, discord, i18n, netplay, selection, session, tabs, updater};
use i18n::t;
use tabs::patches::PatchesState;
use tabs::replays::ReplaysState;

mod desktop;
mod dispatch;
mod game_window;
mod downloads;
mod library;
mod lobby;
mod message;
mod package_notes;
mod patches;
mod play;
mod preview_load;
mod replay;
mod replay_controller;
mod sessions;
mod settings;
mod spectate;
mod view;

pub use message::{Message, RescanFollowup, Tab};
use message::RomAction;

pub struct App {
    config: config::Config,
    /// Background thread that owns the actual config-file writes; see
    /// [`config::Writer`]. `persist_config` queues snapshots on it.
    config_writer: config::Writer,
    tab: Tab,
    scanners: Catalog,
    /// Used to bind each installed session's audio stream
    /// without owning the audio backend. The CPAL Backend lives in
    /// `_audio_backend` so the underlying stream keeps playing.
    audio_binder: audio::LateBinder,
    /// Owns the CPAL stream and its recovery supervisor. The backend
    /// internally follows default-device/config changes, reconnects
    /// after stream failures, and retries while no device is present.
    _audio_backend: Option<audio::cpal::Backend>,

    /// Owned game+save+assets for the current selection. Rebuilt only
    /// when game or save changes; per-frame view() borrows it. This is
    /// also what booting and readying up run on — a netplay-only game
    /// loads through the shared empty editor like everyone else.
    loaded: Option<selection::LoadedSave>,
    /// The Sango Mod and Patches `loaded` was built with.
    loaded_mods: Vec<crate::library::mods::ModKey>,
    /// The preview of the current pick being built off the window
    /// thread, while `loaded` still holds the earlier one.
    preview_loads: preview_load::PreviewLoads,

    /// The local loadout (family / game / save + patch overlay) —
    /// App-level so the lobby settings-resend sees every change the
    /// Play tab's selector makes.
    loadout: sango_library::loadout::Selection,
    play: tabs::play::State,
    replays: ReplaysState,
    replay_controller: replay_controller::Controller,
    patches: PatchesState,
    settings: tabs::settings::State,
    /// Debug tab: constellation gallery shown over the backdrop.
    debug_gallery: bool,
    /// The screen editor, over the whole window while it is open.
    layout_editor: Option<crate::ui::layout_editor::EditorUi>,
    /// Top-bar logo clicks in a row (each within [`LOGO_CLICK_GAP`] of
    /// the last); 7 arm the Debug tab switch.
    logo_clicks: (u8, Option<std::time::Instant>),
    spectate: tabs::spectate::State,
    /// A match being joined from the Spectate tab, until its session opens.
    pending_watch: Option<spectate::PendingWatch>,
    /// The live session's snapshot follow-up, while one is spectated.
    live_follow: Option<spectate::LiveFollow>,
    /// The Spectate list's Noise portraits are being read from a cart.
    spectate_portraits_loading: bool,
    /// A sango://play/<link code> link's search, waiting for the library
    /// scan (the code is already in the Play tab's field).
    pending_play_link: bool,
    /// That search waits for the pick's save, still being built
    /// ([`App::update`] tries it again once the build is done with).
    play_link_waits_on_preview: bool,
    /// The game and Mod and Patches whose save-row pictures are being
    /// built off the UI thread, so each is started once
    /// ([`App::sync_save_pictures`]).
    save_pictures_building: Option<(crate::library::rom::GameRef, Vec<crate::library::mods::ModKey>)>,
    startup_watch_link: Option<String>,
    rom_actions: Vec<RomAction>,
    welcome: tabs::welcome::State,
    netplay: netplay::State,

    /// Owns the active runtime and its presentation, including post-match results.
    session: session::State,

    /// Discord rich-presence client (background tokio task auto-
    /// reconnects). Activity is pushed once per second via the
    /// `DiscordTick` subscription, plus on session start/end.
    discord: discord::Client,
    /// Wall-clock when the current session was first observed
    /// active — used as the `start_time` for the
    /// `make_single_player_activity` / `make_in_progress_activity`
    /// timestamps. Reset to `None` when the session ends.
    session_started_at: Option<std::time::SystemTime>,
    /// The 15-minute look at a URL mod list (see
    /// [`Self::refresh_mod_list`]) is running.
    mod_list_refresh_in_flight: bool,
    downloads: downloads::Coordinator,
    /// Self-updater. Polls GitHub every 30 min, streams the
    /// platform installer into the cache dir, and on the
    /// `finish_update` call (or next launch) hands off to the
    /// installer. UI lives in Settings → About; toggle is in
    /// Settings → Network.
    updater: updater::Updater,
    /// Number of in-flight `rescan_off_thread` tasks. Gates the
    /// automatic rescan trigger (tab entry) so it doesn't stack
    /// workers, and the welcome screen's rescan button. A counter
    /// (not a bool) because rescans can overlap
    /// (e.g. a Rescan pressed while an automatic one runs).
    rescans_in_flight: u32,
    /// The welcome screen's automatic folder look is running (see
    /// [`Self::auto_scan`]). Kept apart from `rescans_in_flight` so it
    /// never grays out Next or Rescan.
    auto_scan_in_flight: bool,
    /// State of the initial library read for the current data folder,
    /// or of a check that failed to produce a fresh ROM result.
    library_scan: LibraryScan,
    /// Same, for the startup scan's second stage — the replay index,
    /// which only the replays tab waits on.
    replays_scanned: bool,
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
    screen_enter: anim::Enter,
    /// What the current `screen_enter` moves and which way — see
    /// [`EnterScope`].
    screen_enter_scope: EnterScope,
    /// Two-phase swap between the Play tab's bottom bands (link-code
    /// strip ↔ lobby) — mirrors [`App::lobby_on_screen`], synced after
    /// every update. Runs two transition lengths with a linear ramp:
    /// the view spends the first half sinking + dissolving the
    /// outgoing band into the page surface and the second half
    /// rising + condensing the incoming one out of it, so the swap
    /// reads as the code strip turning into the lobby and back.
    lobby_swap: anim::Transition,
    /// The lobby's last live (phase, lobby) pair, frozen on the
    /// frame the lobby leaves the screen. The exiting half of the
    /// band swap renders from this so the verdict (e.g. the failure
    /// banner being dismissed) holds steady through the dissolve
    /// instead of flashing to the idle handshake line.
    lobby_exit_snapshot: Option<(netplay::Phase, netplay::LobbyState, netplay::ReadyView)>,
    /// A picked package's README or changes, over the Play tab.
    package_note: Option<package_notes::Note>,
    /// Set while an application quit waits for PvP's bounded `Goodbye` send.
    /// Repeated close requests during that short window are ignored.
    exit_pending: bool,
    /// The main window.
    main_window: iced::window::Id,
    /// The game's own windows (see [`game_window`]).
    game_windows: game_window::State,
}

/// See [`App::screen_enter_scope`].
#[derive(Clone, Copy, PartialEq)]
enum EnterScope {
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
const LOGO_CLICK_GAP: std::time::Duration = std::time::Duration::from_millis(1500);

/// How far a pane starts off-position when sliding in.
const PANE_SLIDE: f32 = 28.0;

/// How far the whole window starts off-position on a Root enter.
const ROOT_SLIDE: f32 = 10.0;

/// How often a URL mod list is looked at again: soon enough to notice
/// a new package within the hour, rarely enough not to hammer the host.
const MOD_LIST_REFRESH: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// Identity of what `view` is fundamentally showing. Computed
/// before and after every `update` dispatch; a change means the
/// screen got swapped wholesale and triggers [`App::screen_enter`].
/// (Settings sections and save-view sub-tabs animate themselves —
/// their entrances live in their own state.)
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScreenKey {
    Welcome,
    Session,
    /// The post-match results card (no session active, but
    /// `session.results` is set).
    Results,
    Tabs(Tab),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LibraryScan {
    Pending,
    Complete,
    Failed,
}

impl LibraryScan {
    /// During the initial scan, a configured install keeps the normal
    /// loading view. Only a completed check can send it to ROM setup.
    fn shows_welcome(self, first_launch: bool, roms_ready: bool) -> bool {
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

impl App {
    pub fn new(main_window: iced::window::Settings, launch: LaunchArgs) -> (Self, iced::Task<Message>) {
        let (main_window, open_main) = iced::window::open(main_window);
        let mut config = config::Config::load_or_create();
        let picked_firmware_color = config.pick_default_firmware_color();
        sango_ui::widgets::set_ui_scale(config.ui_scale);
        sango_ui::widgets::set_debug_mode(config.show_debug_tab);
        sango_library::game::set_sf3_direct_input(config.sf3_direct_input);
        sango_library::game::set_sf3_sim15(config.sf3_sim15);
        sango_session::pvp::HOLD_GUESSED.store(config.hold_guessed_frames, std::sync::atomic::Ordering::Relaxed);
        sango_library::game::set_sf3_no_battle_music(config.sf3_no_battle_music);

        let scanners = Catalog::new();
        // The scan itself runs off-thread from the task below: reading
        // and parsing the library is unbounded work (a big replay or ROM
        // collection, a slow disk), and running it here would hold the
        // window closed for its whole duration — iced doesn't open one
        // until this returns. The selection restore that needs the
        // results moves with it, into `RescanFollowup::Boot`.
        // Only the family half is restorable before the scan (the
        // catalog is still empty); `RescanFollowup::Boot` restores the
        // rest once it lands.
        let mut restored = sango_library::loadout::Selection::default();
        restored.restore(&config, &scanners);
        let welcome = tabs::welcome::State::from_nickname(config.nickname.as_deref());

        // Spin up the CPAL audio backend once at startup with the
        // LateBinder as the source. Sessions later bind their
        // MGBAStream into the binder and the CPAL stream keeps going
        // across selections.
        let audio_binder = audio::LateBinder::new();
        audio_binder.set_volume(config.volume);
        let audio_backend = match audio::cpal::Backend::new(audio_binder.clone()) {
            Ok(b) => Some(b),
            Err(e) => {
                log::warn!("audio: cpal supervisor failed to start, running silent: {e:?}");
                None
            }
        };

        // Self-updater. Cache dir must exist before the
        // download stream tries to write into it, but only while the
        // updater is available: switched off, it leaves no folder.
        let updater_cache = updater::updater_cache_dir(&config);
        let mut updater = updater::Updater::new(&updater_cache, config.allow_prerelease_upgrades);
        // Apply any installer left over from a previous
        // session BEFORE the UI comes up — if it succeeds,
        // do_update exits the process here.
        if updater::AVAILABLE {
            let _ = std::fs::create_dir_all(&updater_cache);
            updater.finish_update();
        }
        if updater::AVAILABLE && config.enable_updater {
            updater.set_enabled(true);
        }

        let mut play = tabs::play::State::default();
        // A clicked sango://spectate/<code> link: open the Spectate tab
        // with it filled in.
        let mut spectate = tabs::spectate::State::default();
        let LaunchArgs { link_code: init_link_code, spectate_code: init_spectate_code, play_link: init_play_link } = launch;
        if let Some(code) = &init_spectate_code {
            spectate.open_link(code);
        }
        // CLI `Join <code>` (or Discord deep-link routed through
        // the same channel) lands here — prefill the link code so
        // the user can hit Fight straight away.
        if let Some(code) = &init_link_code {
            play.adopt_link_code(code.clone());
        }
        // A clicked sango://play/<link code> link: filled in the same way,
        // and searched with once the library is scanned.
        if let Some(code) = &init_play_link {
            play.adopt_link_code(code.clone());
        }

        sango_session::audio::KEEP_PITCH.store(config.keep_audio_pitch, std::sync::atomic::Ordering::Relaxed);
        sango_session::audio::LOW_LATENCY_SOLO.store(config.low_latency_audio, std::sync::atomic::Ordering::Relaxed);
        let replays = ReplaysState::with_export_settings(&config);
        let mut app = Self {
            config,
            config_writer: config::Writer::new(),
            tab: if init_spectate_code.is_some() { Tab::Spectate } else { Tab::Play },
            welcome,
            settings: tabs::settings::State::default(),
            debug_gallery: true,
            layout_editor: None,
            logo_clicks: (0, None),
            spectate,
            pending_watch: None,
            live_follow: None,
            spectate_portraits_loading: false,
            pending_play_link: init_play_link.is_some(),
            play_link_waits_on_preview: false,
            save_pictures_building: None,
            startup_watch_link: init_spectate_code,
            rom_actions: Vec::new(),
            scanners,
            audio_binder,
            _audio_backend: audio_backend,
            loaded: None,
            loaded_mods: Vec::new(),
            preview_loads: preview_load::PreviewLoads::default(),
            loadout: restored,
            play,
            replays,
            patches: PatchesState::default(),
            session: session::State::new(),
            netplay: netplay::State::new(),
            discord: discord::Client::new(),
            session_started_at: None,
            mod_list_refresh_in_flight: false,
            downloads: downloads::Coordinator::default(),
            replay_controller: replay_controller::Controller::default(),
            updater,
            rescans_in_flight: 0,
            auto_scan_in_flight: false,
            library_scan: LibraryScan::Pending,
            replays_scanned: false,
            // Start at rest (no launch animation) — progress 1.0
            // and not animating until first triggered.
            screen_enter: anim::Enter::default(),
            screen_enter_scope: EnterScope::Root { dy: ROOT_SLIDE },
            lobby_swap: anim::Transition::swap(false),
            lobby_exit_snapshot: None,
            package_note: None,
            exit_pending: false,
            main_window,
            game_windows: Default::default(),
        };
        if picked_firmware_color {
            app.persist_config();
        }
        let scan = app.boot_scan();
        (app, iced::Task::batch([open_main.discard(), scan]))
    }

    /// Queue `self.config` for persistence on the background writer —
    /// the render thread never blocks on the disk. Write failures are
    /// logged by the writer thread.
    fn persist_config(&self) {
        self.config_writer.write(self.config.clone());
    }

    /// New DS screen settings. Sizes dragged in the layout editor show in
    /// the Custom sizing's boxes too.
    /// Sets one configuration's screen settings. The Custom size boxes
    /// (Manual mode) follow the configuration they show.
    fn set_ds_display(&mut self, key: crate::config::DsLayoutKey, d: crate::config::DsDisplay) {
        let old = self.config.display(key);
        self.config.set_display(key, d);
        // Custom with Hybrid mode on: every large copy gets its place.
        if d.layout == crate::platform::video::ds_layout::LayoutType::Custom && d.hybrid_for(key) {
            let scene = crate::ui::layout_editor::scene_for(&self.config, key);
            let seeded = crate::ui::layout_editor::with_large_places(&scene);
            if seeded != scene.display {
                self.config.set_display(key, seeded);
            }
        }
        if key == self.settings.ds_key() {
            let text = |v: f32| if v.fract() == 0.0 { format!("{v}") } else { format!("{v:.2}") };
            if d.custom_top != old.custom_top {
                self.config.ds_custom_top = text(d.custom_top);
            }
            if d.custom_bottom != old.custom_bottom {
                self.config.ds_custom_bottom = text(d.custom_bottom);
            }
        }
    }
}

impl App {
    fn sf3_roms_ready(&self) -> bool {
        self.library_scan == LibraryScan::Complete
            && self.scanners.roms.read().sf3_complete(&self.config.roms_path())
    }

    fn shows_welcome(&self) -> bool {
        self.library_scan.shows_welcome(self.config.shows_first_launch(), self.sf3_roms_ready())
    }

    fn main_ready(&self) -> bool {
        !self.config.shows_first_launch() && self.sf3_roms_ready()
    }

    pub fn title(&self, id: iced::window::Id) -> String {
        self.game_window_title(id)
            .unwrap_or_else(|| t!(&self.config.language, "window-title"))
    }

    /// What `view` is fundamentally showing right now. A change
    /// across an `update` dispatch means the screen was swapped
    /// wholesale — the trigger for [`App::screen_enter`].
    fn screen_key(&self) -> ScreenKey {
        if self.shows_welcome() {
            ScreenKey::Welcome
        } else if self.session.is_active() {
            ScreenKey::Session
        } else if self.session.results.is_some() {
            ScreenKey::Results
        } else {
            ScreenKey::Tabs(self.tab)
        }
    }

    /// Whether the Play tab's bottom band is the lobby (a netplay
    /// attempt is in flight, failed-but-not-dismissed, or handing
    /// off) rather than the link-code strip. Drives
    /// [`App::lobby_swap`] and the nav badge on the Play tab.
    /// `Failed` counts: the lobby stays up as a sticky failure
    /// banner until the user cancels it.
    fn lobby_on_screen(&self) -> bool {
        matches!(
            self.netplay.phase,
            netplay::Phase::Connecting { .. }
                | netplay::Phase::Negotiating { .. }
                | netplay::Phase::Lobby { .. }
                | netplay::Phase::Failed { .. }
        ) || self.netplay.handoff_pending()
    }

    pub fn subscription(&self) -> iced::Subscription<Message> {
        let mut subs = vec![
            session::subscription(&self.session).map(Message::Session),
            netplay::subscription(&self.netplay).map(Message::Netplay),
            // 1 Hz Discord refresh — cheap (compares activity for
            // equality before re-sending) and gives us the join-
            // secret pickup loop too.
            iced::time::every(std::time::Duration::from_secs(1)).map(|_| Message::DiscordTick),
            // Window events drive the geometry-persistence loop.
            iced::window::events().map(|(id, ev)| Message::Window(id, ev)),
            // sango:// links handed over by a Sango started after this one.
            crate::spectate_link::incoming().map(|link| match link {
                crate::spectate_link::Link::Spectate(code) => Message::OpenSpectateLink(code),
                crate::spectate_link::Link::Play(code) => Message::OpenPlayLink(code),
            }),
        ];
        // Spectating: a joining watch opens its session, and a new live
        // session catches up to the live edge, off this tick.
        let main_ready = self.main_ready();
        if main_ready && self.live_tick_wanted() {
            subs.push(iced::time::every(std::time::Duration::from_millis(250)).map(|_| Message::LiveTick));
        }
        // The Spectate tab's public list keeps itself fresh while shown
        // (its boxes' HP and Noise come about once a second).
        if main_ready && self.tab == Tab::Spectate && !self.session.is_active() {
            subs.push(
                iced::time::every(std::time::Duration::from_secs(2))
                    .map(|_| Message::Spectate(tabs::spectate::Message::Refresh)),
            );
            // The boxes' running clocks.
            subs.push(
                iced::time::every(std::time::Duration::from_secs(1))
                    .map(|_| Message::Spectate(tabs::spectate::Message::Tick)),
            );
            // The HP boxes rolling and flashing, at the battle's step rate.
            if self.spectate.hp_rolling() {
                subs.push(
                    iced::time::every(tabs::spectate::HP_STEP)
                        .map(|_| Message::Spectate(tabs::spectate::Message::HpFrame)),
                );
            }
        }
        // Per-frame redraw driver, alive only while something is
        // actually moving: any registered animation mid-flight
        // (screen entrances, overlay transitions, pane enters —
        // they all `kick` the shared registry when they start) or
        // the Play tab's pulsing connection-status line. The menu
        // UI otherwise redraws on events only, so dropping this
        // when idle is what keeps animations from costing 60 fps
        // forever.
        let waiting_pulse_on_screen = !self.session.is_active()
            && self.tab == Tab::Play
            && match &self.netplay.phase {
                netplay::Phase::Connecting { .. } | netplay::Phase::Negotiating { .. } => true,
                // The lobby's "waiting for opponent data" handshake
                // line pulses too, until both sides' settings land.
                netplay::Phase::Lobby { .. } => {
                    self.netplay.lobby.local.is_none() || self.netplay.lobby.remote.is_none()
                }
                _ => false,
            };
        // The input settings pane needs redraws too: its live binding
        // highlight polls the gamepad from the SDL pump, which only runs
        // on RedrawRequested — with no session (whose vblank notify
        // drives redraws) and no animation, a pad press would otherwise
        // sit unseen until some other event happened to redraw.
        let input_pane_on_screen = !self.session.is_active()
            && self.tab == Tab::Settings
            && self.settings.active_tab == tabs::settings::SettingsTab::Input;
        // The welcome screen's ROMs and Saves pages and the Play tab look
        // at their folders by themselves.
        if self.auto_scan_targets() != (false, false) {
            subs.push(iced::time::every(std::time::Duration::from_secs(2)).map(|_| Message::AutoScan));
        }
        // The web mod lists (Sango's main one, the player's URL) are
        // looked at again every 15 minutes, so a package published
        // meanwhile shows up without a restart.
        if main_ready && self.config.enable_patch_autoupdate && !crate::library::mods::remotes(&self.config).is_empty() {
            subs.push(iced::time::every(MOD_LIST_REFRESH).map(|_| Message::RefreshModList));
        }
        if anim::any_active() || waiting_pulse_on_screen || input_pane_on_screen {
            subs.push(match anim::frame_pace() {
                // VSync off: a timer at the display's refresh rate, not
                // the window's (unpaced) frames.
                Some(pace) => iced::time::every(pace).map(|_| Message::AnimTick),
                None => iced::window::frames().map(|_| Message::AnimTick),
            });
        }
        iced::Subscription::batch(subs)
    }
}

#[cfg(test)]
mod tests {
    use super::{LibraryScan, RescanFollowup, Tab};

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
