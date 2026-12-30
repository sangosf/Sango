//! Building the [`App`] at launch, and writing its config back.

use super::*;

impl App {
    pub fn new(main_window: iced::window::Settings, launch: LaunchArgs) -> (Self, iced::Task<Message>) {
        let (main_window, open_main) = iced::window::open(main_window);
        let mut config = config::Config::load_or_create();
        let picked_firmware_color = config.pick_default_firmware_color();
        sango_ui::widgets::set_ui_scale(config.ui_scale);
        sango_ui::widgets::set_debug_mode(config.show_debug_tab);
        sango_library::game::set_sf3_direct_input(config.sf3_direct_input);
        sango_library::game::set_sf3_sim14(config.sf3_sim14);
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
        let mut updater = updater::Updater::new(&updater_cache, false);
        // Apply any installer left over from a previous
        // session BEFORE the UI comes up — if it succeeds,
        // do_update exits the process here. With automatic updates
        // off, one left over is thrown away instead.
        if updater::AVAILABLE {
            let _ = std::fs::create_dir_all(&updater_cache);
            if config.enable_updater {
                updater.finish_update();
            } else {
                updater.discard_downloads();
            }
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
            debug_backdrop_only: false,
            debug_playback: Default::default(),
            layout_editor: None,
            logo_clicks: (0, None),
            spectate,
            pending_watch: None,
            live_follow: None,
            spectate_portraits_loading: false,
            live_match_ids: Default::default(),
            live_matches_seen: Default::default(),
            pending_play_link: init_play_link.is_some(),
            play_link_waits_on_preview: false,
            family_enter_waits_on_preview: false,
            save_pictures_building: None,
            region_warm: None,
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
            stack_check_seq: 0,
            downloads: downloads::Coordinator::default(),
            package_updates: Vec::new(),
            replay_controller: replay_controller::Controller::default(),
            updater,
            rescans_in_flight: 0,
            auto_scan_in_flight: false,
            library_scan: LibraryScan::Pending,
            replays_scanned: false,
            replay_stats_after_setup: false,
            // Start at rest (no launch animation) — progress 1.0
            // and not animating until first triggered.
            screen_enter: anim::Enter::default(),
            screen_enter_scope: EnterScope::Root { dy: ROOT_SLIDE },
            lobby_swap: anim::Transition::swap(false),
            lobby_exit_snapshot: None,
            package_note: None,
            update_note: None,
            update_offered: None,
            exit_pending: false,
            main_window,
            game_windows: Default::default(),
        };
        if picked_firmware_color {
            app.persist_config();
        }
        let scan = app.boot_scan();
        // The public list once at start, for the Spectate tab's dot: a
        // match being played can be watched.
        let live = app.refresh_live_list();
        (app, iced::Task::batch([open_main.discard(), scan, live]))
    }

    /// Queue `self.config` for persistence on the background writer —
    /// the render thread never blocks on the disk. Write failures are
    /// logged by the writer thread.
    pub(super) fn persist_config(&self) {
        self.config_writer.write(self.config.clone());
    }

    /// New DS screen settings. Sizes dragged in the layout editor show in
    /// the Custom sizing's boxes too.
    /// Sets one configuration's screen settings. The Custom size boxes
    /// (Manual mode) follow the configuration they show.
    pub(super) fn set_ds_display(&mut self, key: crate::config::DsLayoutKey, d: crate::config::DsDisplay) {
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
