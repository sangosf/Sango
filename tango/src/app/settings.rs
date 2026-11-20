//! Settings and first-run actions.

use super::desktop::open_url;
use super::{App, Message, RescanFollowup};
use crate::platform::input;
use crate::tabs;

impl App {
    pub(super) fn update_settings(&mut self, msg: tabs::settings::Message) -> iced::Task<Message> {
        use tabs::settings::Effect as E;
        let change = match self.settings.update(msg) {
            None => return iced::Task::none(),
            Some(E::Change(change)) => change,
            Some(E::OpenUrl(url)) => return open_url(&url),
            // A rescan reads the mod list, fetching a remote one first.
            Some(E::ReloadModList) => return self.rescan_off_thread(RescanFollowup::Refresh),
            // Kicks the installer and exits the process on success.
            Some(E::InstallUpdate) => {
                if crate::updater::AVAILABLE {
                    self.updater.finish_update();
                }
                return iced::Task::none();
            }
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
            C::Nickname(s) => self.config.nickname = if s.is_empty() { None } else { Some(s) },
            C::StreamerMode(b) => self.config.streamer_mode = b,
            C::ShowFirstLaunch(b) => {
                self.config.show_first_launch = b;
                if b {
                    // Start the screen over from the saved nickname.
                    self.welcome = tabs::welcome::State::from_nickname(self.config.nickname.as_deref());
                }
            }
            C::MatchmakingEndpoint(s) => self.config.matchmaking_endpoint = s,
            C::RelayMode(m) => self.config.relay_mode = m,
            C::PatchRepo(s) => self.config.patch_repo = s,
            C::ModList(s) => self.config.mod_list = s,
            C::DataPath(path) => {
                self.config.data_path = path;
                // Make sure the standard subfolders exist in the new location
                // so scanners and writers have somewhere to go.
                for dir in [
                    self.config.roms_path(),
                    self.config.saves_path(),
                    self.config.patches_path(),
                    self.config.replays_path(),
                    self.config.logs_path(),
                ] {
                    let _ = std::fs::create_dir_all(&dir);
                }
                // Re-point the patch autoupdater at the new patches folder
                // (it captured the old path at construction), and re-scan
                // off the UI thread so the new folder's contents show up.
                // The self-updater cache and log file follow the new path
                // on next launch.
                self.patch_autoupdater = crate::library::autoupdate::Autoupdater::new(
                    self.config.patches_path(),
                    self.config.patch_repo.clone(),
                    self.scanners.patches.clone(),
                );
                if self.config.enable_patch_autoupdate {
                    self.patch_autoupdater.start();
                }
                self.persist_config();
                return self.rescan_off_thread(RescanFollowup::Refresh);
            }
            C::PatchAutoupdate(b) => {
                self.config.enable_patch_autoupdate = b;
                if b {
                    self.patch_autoupdater.start();
                } else {
                    self.patch_autoupdater.stop();
                }
            }
            C::VideoFilter(s) => self.config.video_filter = s,
            C::FractionalScaling(b) => self.config.fractional_scaling = b,
            C::DsDisplay(d) => self.config.ds_display = d,
            C::DsCustomSize(top, s) => {
                // Only a number goes in: digits, and one point with
                // Fractional scaling on.
                let mut point = !self.config.fractional_scaling;
                let s: String = s
                    .chars()
                    .filter(|c| c.is_ascii_digit() || (*c == '.' && !std::mem::replace(&mut point, true)))
                    .collect();
                if let Some(v) = crate::config::parse_ds_multiplier(&s, self.config.fractional_scaling) {
                    if top {
                        self.config.ds_display.custom_top = v;
                    } else {
                        self.config.ds_display.custom_bottom = v;
                    }
                }
                if top {
                    self.config.ds_custom_top = s;
                } else {
                    self.config.ds_custom_bottom = s;
                }
            }
            C::DsSwap(b) => self.config.ds_display.swap = b,
            C::DsSwapEmphasis(b) => self.config.ds_display.swap_emphasis = b,
            C::DsFilter(b) => self.config.ds_display.filter = b,
            // Live: the view hands the renderer to the session every
            // repaint.
            C::DsRendering(r) => self.config.ds_rendering = r,
            C::DsHiresCoordinates(b) => self.config.ds_rendering.hires_coordinates = b,
            C::DsBetterPolygons(b) => self.config.ds_rendering.better_polygons = b,
            // Taken when the window is made: applies after a restart.
            C::Vsync(b) => self.config.vsync = b,
            C::NetgraphMovesScreen(b) => self.config.netgraph_moves_screen = b,
            C::Fullscreen(b) => {
                self.config.fullscreen = b;
                self.persist_config();
                let mode = if b {
                    iced::window::Mode::Fullscreen
                } else {
                    iced::window::Mode::Windowed
                };
                return iced::window::latest().and_then(move |id| iced::window::set_mode(id, mode));
            }
            C::UiScale(s) => {
                self.config.ui_scale = s;
                tango_ui::widgets::set_ui_scale(s);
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
                return iced::window::latest().and_then(move |id| {
                    let resize = iced::window::resize(id, size);
                    if was_fullscreen {
                        iced::window::set_mode(id, iced::window::Mode::Windowed).chain(resize)
                    } else {
                        resize
                    }
                });
            }
            C::EnableUpdater(b) => {
                self.config.enable_updater = b;
                self.updater.set_enabled(b && crate::updater::AVAILABLE);
            }
            C::AllowPrereleaseUpgrades(b) => {
                // Sampled by Updater at start; takes effect on
                // next launch. Config change still gets
                // persisted so it survives the restart.
                self.config.allow_prerelease_upgrades = b;
            }
            C::Volume(v) => {
                let v = v.clamp(0.0, 1.0);
                self.config.volume = v;
                self.audio_binder.set_volume(v);
            }
            // Live: the stream reads it every fill.
            C::KeepAudioPitch(b) => {
                self.config.keep_audio_pitch = b;
                tango_session::audio::KEEP_PITCH.store(b, std::sync::atomic::Ordering::Relaxed);
            }
            // Sampled by spawn_pvp at match start; nothing live to poke.
            // Sampled when the next PvP session is installed
            // (Message::PvpSessionBuilt); nothing live to poke.
            C::ShowOpponentSetup(b) => self.config.show_opponent_setup = b,
            // Sampled when the next match starts (and by the lobby's
            // sim-version check); nothing live to poke.
            C::Sf3DirectInput(b) => {
                self.config.sf3_direct_input = b;
                tango_library::game::set_sf3_direct_input(b);
            }
            C::Theme(t) => self.config.theme = t,
            C::Accent(a) => self.config.accent = a,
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

    pub(super) fn update_welcome(&mut self, msg: tabs::welcome::Message) -> iced::Task<Message> {
        use tabs::welcome::Message as M;
        match msg {
            M::NicknameChanged(s) => {
                self.welcome.nickname_draft = s;
                iced::Task::none()
            }
            M::Continue => {
                if let Some(nickname) = self.welcome.finalize_nickname() {
                    self.config.nickname = Some(nickname);
                    self.config.show_first_launch = false;
                    self.persist_config();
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
                tango_ui::widgets::set_ui_scale(s);
                self.persist_config();
                iced::Task::none()
            }
            M::Next => {
                self.welcome.page = self.welcome.page.next();
                iced::Task::none()
            }
            M::Back => {
                self.welcome.page = self.welcome.page.back();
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
            M::OpenSavesFolder => {
                let p = self.config.saves_path();
                let _ = std::fs::create_dir_all(&p);
                if let Err(e) = open::that(&p) {
                    log::error!("open saves folder: {e}");
                }
                iced::Task::none()
            }
            M::RescanRoms => self.rescan_off_thread(RescanFollowup::Refresh),
        }
    }
}
