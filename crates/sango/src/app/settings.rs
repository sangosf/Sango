//! Settings and first-run actions.

use super::desktop::open_url;
use super::{App, LibraryScan, Message, RescanFollowup};
use crate::config::nickname_overflow;
use crate::platform::input;
use crate::tabs;

impl App {
    pub(super) fn update_settings(&mut self, msg: tabs::settings::Message) -> iced::Task<Message> {
        use tabs::settings::Effect as E;
        let change = match self.settings.update(msg) {
            None => return iced::Task::none(),
            Some(E::Change(change)) => {
                // Typed places are shown until something else moves the
                // screens.
                if !matches!(change, tabs::settings::ConfigChange::DsPlace(..)) {
                    self.settings.place_drafts.clear();
                }
                change
            }
            Some(E::OpenUrl(url)) => return open_url(&url),
            // A rescan reads the mod list, fetching a remote one first.
            Some(E::ReloadModList) => return self.rescan_off_thread(RescanFollowup::Refresh),
            // The screens editor, over the whole window: the running
            // session's screens (the settings overlay steps aside), else
            // labeled boxes for a kind of session picked in it.
            Some(E::EditScreenLayout) => {
                let (context, hidden) = if self.session.is_active() {
                    self.session.settings.close();
                    (
                        crate::session::view::layout_context(&self.session),
                        crate::session::view::live_custom_screens_hidden(&self.session),
                    )
                } else {
                    // The configuration Manual mode shows.
                    let key = self.settings.ds_key();
                    (key.context, key.hidden)
                };
                self.layout_editor = Some(crate::ui::layout_editor::EditorUi {
                    context,
                    hidden,
                    collapsed: false,
                });
                return iced::Task::none();
            }
            // Kicks the installer and exits the process on success.
            Some(E::InstallUpdate) => {
                if crate::updater::AVAILABLE && self.config.enable_updater && !crate::updater::fake_update_on() {
                    self.updater.finish_update();
                }
                return iced::Task::none();
            }
            Some(E::OpenDataFolder) => return super::desktop::open_path(self.config.data_path.clone()),
            // The data-folder "Change…" button opens a native folder
            // picker, which answers asynchronously as DataFolderPicked.
            Some(E::PickDataFolder) => {
                let initial = self.config.data_path.clone();
                return iced::Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_directory(&initial)
                            .pick_folder()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    |path| Message::Settings(tabs::settings::Message::DataFolderPicked(path)),
                );
            }
        };
        use tabs::settings::ConfigChange as C;
        match change {
            C::Language(l) => self.config.language = l,
            C::Nickname(s) if nickname_overflow(&s).is_none() => {
                self.config.nickname = if s.is_empty() { None } else { Some(s) };
            }
            C::Nickname(_) => return iced::Task::none(),
            C::StreamerMode(b) => self.config.streamer_mode = b,
            // Not over a match, a watch or a lobby: the screen would hide
            // it, and its answers would be held back until it's done.
            C::ShowFirstLaunch(true) | C::DataPath(_) if self.match_going() => {
                log::info!("settings: first launch screen / data folder change skipped while a match is going");
                return iced::Task::none();
            }
            C::ShowFirstLaunch(b) => {
                self.config.show_first_launch = b;
                if b {
                    // Start the screen over from the saved nickname.
                    self.welcome = tabs::welcome::State::from_nickname(self.config.nickname.as_deref());
                }
            }
            C::MatchmakingEndpoint(s) => self.config.matchmaking_endpoint = s,
            C::SpectateEndpoint(s) => self.config.spectate_endpoint = s,
            C::RelayMode(m) => self.config.relay_mode = m,
            C::ModList(s) => self.config.mod_list = s,
            C::DataPath(path) => {
                if self.config.data_path == path {
                    return iced::Task::none();
                }
                self.config.data_path = path;
                self.library_scan = LibraryScan::Pending;
                self.drop_loaded();
                // Make sure the standard subfolders exist in the new location
                // so scanners and writers have somewhere to go.
                for dir in [
                    self.config.roms_path(),
                    self.config.saves_path(),
                    self.config.replays_path(),
                    self.config.logs_path(),
                ] {
                    let _ = std::fs::create_dir_all(&dir);
                }
                // Re-scan off the UI thread so the new folder's contents
                // show up. The self-updater cache and log file follow the
                // new path on next launch.
                self.persist_config();
                return self.rescan_off_thread(RescanFollowup::DataFolder);
            }
            C::VideoFilter(s) => self.config.video_filter = s,
            C::FractionalScaling(b) => self.config.fractional_scaling = b,
            C::DsDisplay(d) => self.set_ds_display(self.settings.ds_key(), d),
            // The Custom size boxes show the picked configuration's.
            C::DsShownConfig => {
                let d = self.config.display(self.settings.ds_key());
                let text = |v: f32| if v.fract() == 0.0 { format!("{v}") } else { format!("{v:.2}") };
                self.config.ds_custom_top = text(d.custom_top);
                self.config.ds_custom_bottom = text(d.custom_bottom);
                return iced::Task::none();
            }
            C::DsCustomSize(top, s) => {
                // Only a number goes in: digits, and one point with
                // Fractional scaling on.
                let mut point = !self.config.fractional_scaling;
                let s: String = s
                    .chars()
                    .filter(|c| c.is_ascii_digit() || (*c == '.' && !std::mem::replace(&mut point, true)))
                    .collect();
                if let Some(v) = crate::config::parse_ds_multiplier(&s, self.config.fractional_scaling) {
                    let key = self.settings.ds_key();
                    let mut d = self.config.display(key);
                    if top {
                        d.custom_top = v;
                    } else {
                        d.custom_bottom = v;
                    }
                    self.config.set_display(key, d);
                }
                if top {
                    self.config.ds_custom_top = s;
                } else {
                    self.config.ds_custom_bottom = s;
                }
            }
            C::DsSwap(b) => {
                let key = self.settings.ds_key();
                let mut d = self.config.display(key);
                d.swap = b;
                self.config.set_display(key, d);
            }
            C::DsSwapEmphasis(b) => {
                let key = self.settings.ds_key();
                let mut d = self.config.display(key);
                d.swap_emphasis = b;
                self.config.set_display(key, d);
            }
            C::DsHybrid(b) => {
                let key = self.settings.ds_key();
                let scene = crate::ui::layout_editor::scene_for(&self.config, key);
                self.set_ds_display(key, crate::ui::layout_editor::with_hybrid(&scene, b));
            }
            C::DsEditMode(m) => self.config.ds_edit_mode = m,
            C::DsPlace((index, console, spot, field), value) => {
                use crate::ui::layout_editor::{self as editor, PlaceField};
                let key = crate::config::DsLayoutKey::ALL[index.min(crate::config::DsLayoutKey::ALL.len() - 1)];
                let fractional = self.config.fractional_scaling;
                // Sizes: as the Custom sizing takes them; places: at
                // least 0.
                let value = match field {
                    PlaceField::Size => crate::config::parse_ds_multiplier(&format!("{value}"), fractional),
                    _ => Some(value.max(0.0)),
                };
                if let Some(value) = value {
                    let scene = editor::scene_for(&self.config, key);
                    let d = editor::with_position(&scene, console, spot, field, value);
                    self.set_ds_display(key, d);
                }
            }
            // Interactive mode picks no configuration: all of them.
            C::DsFilter(b) if self.config.ds_edit_mode == crate::config::DsEditMode::Interactive => {
                self.config.set_filter_everywhere(b);
            }
            C::DsFilter(b) => {
                let key = self.settings.ds_key();
                let mut d = self.config.display(key);
                d.filter = b;
                self.config.set_display(key, d);
            }
            // Live: the view hands the renderer to the session every
            // repaint.
            C::DsRendering(r) => self.config.ds_rendering = r,
            C::DsHiresCoordinates(b) => self.config.ds_rendering.hires_coordinates = b,
            C::DsBetterPolygons(b) => self.config.ds_rendering.better_polygons = b,
            // Taken when the window is made: applies after a restart.
            C::Vsync(b) => self.config.vsync = b,
            C::FastVsync(b) => self.config.fast_vsync = b,
            C::NetgraphMovesScreen(b) => self.config.netgraph_moves_screen = b,
            C::ShowFps(b) => self.config.show_fps = b,
            // The game's windows open or close after this message.
            C::GameWindow(g) => self.config.game_window = g,
            C::HideMouse(b) => self.config.hide_mouse = b,
            C::HideMouseSeconds(n) => self.config.hide_mouse_seconds = n,
            C::HideNetgraph(b) => {
                self.config.hide_netgraph = b;
                if b {
                    self.session.frame_delay_control = crate::ui::anim::Overlay::new(false);
                }
            }
            C::Fullscreen(b) => {
                self.config.fullscreen = b;
                self.persist_config();
                let mode = if b {
                    iced::window::Mode::Fullscreen
                } else {
                    iced::window::Mode::Windowed
                };
                return iced::window::set_mode(self.main_window, mode);
            }
            C::UiScale(s) => {
                self.config.ui_scale = s;
                sango_ui::widgets::set_ui_scale(s);
            }
            C::Resolution(w, h) => {
                // Picking a windowed resolution implies leaving
                // fullscreen — iced's Mode::Fullscreen is
                // borderless and always covers the monitor, so a
                // sub-monitor resize has no visible effect until
                // we drop back to Windowed. Do both atomically.
                let was_fullscreen = self.config.fullscreen;
                self.config.fullscreen = false;
                self.config.last_window_size = Some((w, h));
                self.persist_config();
                let size = iced::Size::new(w, h);
                let id = self.main_window;
                let resize = iced::window::resize(id, size);
                return if was_fullscreen {
                    iced::window::set_mode(id, iced::window::Mode::Windowed).chain(resize)
                } else {
                    resize
                };
            }
            C::EnableUpdater(b) => {
                self.config.enable_updater = b;
                self.updater.set_enabled(b && crate::updater::AVAILABLE);
            }
            C::Volume(v) => {
                let v = v.clamp(0.0, 1.0);
                self.config.volume = v;
                self.audio_binder.set_volume(v);
            }
            // Live: the stream reads it every fill.
            C::KeepAudioPitch(b) => {
                self.config.keep_audio_pitch = b;
                sango_session::audio::KEEP_PITCH.store(b, std::sync::atomic::Ordering::Relaxed);
            }
            // Live: the stream reads it every fill.
            C::LowLatencyAudio(b) => {
                self.config.low_latency_audio = b;
                sango_session::audio::LOW_LATENCY_SOLO.store(b, std::sync::atomic::Ordering::Relaxed);
            }
            // Live: the sound traps read it on every driver pass.
            C::Sf3NoBattleMusic(b) => {
                self.config.sf3_no_battle_music = b;
                sango_library::game::set_sf3_no_battle_music(b);
            }
            // Sampled by spawn_pvp at match start; nothing live to poke.
            // Sampled when the next PvP session is installed
            // (Message::PvpSessionBuilt); nothing live to poke.
            C::ShowOpponentSetup(b) => self.config.show_opponent_setup = b,
            // Sampled when the next match starts (and by the lobby's
            // sim-version check); nothing live to poke.
            C::Sf3DirectInput(b) => {
                self.config.sf3_direct_input = b;
                sango_library::game::set_sf3_direct_input(b);
            }
            // The same: sampled when the next match starts, and by the
            // lobby's sim-version check.
            C::Sf3Sim14(b) => {
                self.config.sf3_sim14 = b;
                sango_library::game::set_sf3_sim14(b);
            }
            // Sampled when the next single-player session starts.
            C::Sf3SoloInput(b) => self.config.sf3_solo_input = b,
            // A running match reads it every tick.
            C::HoldGuessed(b) => {
                self.config.hold_guessed_frames = b;
                sango_session::pvp::HOLD_GUESSED.store(b, std::sync::atomic::Ordering::Relaxed);
            }
            C::Theme(t) => self.config.theme = t,
            C::Accent(a) => self.config.accent = a,
            C::FirmwareColor(color) => self.config.firmware_color = Some(color),
            C::AddInputBinding(slot, binding) => {
                let bindings = self.config.input_mapping.slot_mut(slot);
                // Avoid dupes — a single binding could be added
                // twice if the user hits the same key fast.
                if !bindings.contains(&binding) {
                    bindings.push(binding);
                }
            }
            C::RemoveInputBinding(slot, idx) => {
                let bindings = self.config.input_mapping.slot_mut(slot);
                if idx < bindings.len() {
                    bindings.remove(idx);
                }
            }
            C::ResetInputBindings => {
                self.config.input_mapping = input::Mapping::default();
            }
        }
        self.persist_config();
        iced::Task::none()
    }

    /// The first-launch ROMs page's checklist, from the last scan.
    pub(super) fn rom_checklist(&self) -> tabs::welcome::RomChecklist {
        use crate::library::rom::SF3_REGION_PAIRS;
        use tabs::welcome::{ReleaseCheck, RomState};
        let checklist = self.scanners.roms.read().sf3_checklist(&self.config.roms_path());
        let check = |i: usize| {
            let modified: Vec<String> = checklist.rejected[i]
                .iter()
                .map(|r| r.path.file_name().unwrap_or(r.path.as_os_str()).to_string_lossy().into_owned())
                .collect();
            let state = if checklist.verified[i] {
                RomState::Clean
            } else if !modified.is_empty() {
                RomState::Modified
            } else {
                RomState::Missing
            };
            ReleaseCheck { state, modified }
        };
        let [sf1, sf2] = crate::library::rom::older_star_force_found();
        tabs::welcome::RomChecklist {
            sf3: SF3_REGION_PAIRS.map(|pair| pair.map(check)),
            sf1,
            sf2,
            ready: self.sf3_roms_ready(),
        }
    }

    /// Whether the first-launch screen lets setup go on past the ROMs
    /// page: the scan's answer, or the debug buttons' made-up one (only
    /// while the Debug tab is on).
    pub(super) fn welcome_roms_ready(&self) -> bool {
        self.config
            .show_debug_tab
            .then(|| self.welcome.debug.ready_over(&self.rom_checklist()))
            .flatten()
            .unwrap_or_else(|| self.sf3_roms_ready())
    }

    pub(super) fn update_welcome(&mut self, msg: tabs::welcome::Message) -> iced::Task<Message> {
        use tabs::welcome::Message as M;
        use tabs::welcome::Page;
        let wizard = self.config.shows_first_launch();
        let roms_ready = self.welcome_roms_ready();
        let page = self.welcome.visible_page(roms_ready, !wizard);
        match msg {
            M::NicknameChanged(s) if nickname_overflow(&s).is_none() => {
                self.welcome.nickname_draft = s;
                iced::Task::none()
            }
            M::Continue if wizard && page == Page::Nickname && !self.is_rescanning() && self.rom_actions.is_empty() => {
                if let Some(nickname) = self.welcome.finalize_nickname(roms_ready) {
                    self.config.nickname = Some(nickname);
                    self.config.show_first_launch = false;
                    self.persist_config();
                    // A first save made now is picked up by a rescan,
                    // which resumes the main screen once it's in.
                    if self.make_first_save() {
                        return self.rescan_off_thread(RescanFollowup::DataFolder);
                    }
                    return self.resume_after_setup();
                }
                iced::Task::none()
            }
            M::LanguageSelected(l) => {
                self.config.language = l;
                self.persist_config();
                iced::Task::none()
            }
            M::UiScaleChanged(s) => {
                self.config.ui_scale = s;
                sango_ui::widgets::set_ui_scale(s);
                self.persist_config();
                iced::Task::none()
            }
            M::FirmwareColorChanged(color) => {
                self.config.firmware_color = Some(color);
                self.persist_config();
                iced::Task::none()
            }
            M::Next if wizard && (page != Page::Roms || (roms_ready && !self.is_rescanning() && self.rom_actions.is_empty())) => {
                self.welcome.page = page.next();
                iced::Task::none()
            }
            M::Back if wizard => {
                self.welcome.page = page.back();
                iced::Task::none()
            }
            M::OpenRomsFolder => {
                let p = self.config.roms_path();
                let _ = std::fs::create_dir_all(&p);
                if let Err(e) = open::that(&p) {
                    log::error!("open roms folder: {e}");
                }
                iced::Task::none()
            }
            M::OpenSavesFolder if wizard && page == Page::Saves => {
                let p = self.config.saves_path();
                let _ = std::fs::create_dir_all(&p);
                if let Err(e) = open::that(&p) {
                    log::error!("open saves folder: {e}");
                }
                iced::Task::none()
            }
            M::RescanRoms if !self.is_rescanning() && self.rom_actions.is_empty() => {
                self.rescan_off_thread(RescanFollowup::Welcome)
            }
            M::DebugRelease(..) | M::DebugArt(..) | M::DebugReset if self.config.show_debug_tab => {
                self.welcome.debug.update(&msg);
                iced::Task::none()
            }
            _ => iced::Task::none(),
        }
    }
}
