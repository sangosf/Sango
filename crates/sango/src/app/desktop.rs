//! Window lifecycle, clipboard, file manager, and Discord integration.

use super::{App, Message, ScreenKey, Tab};
use crate::{discord, netplay, session};

/// Allow PvP's bounded Goodbye send to finish before the runtime exits.
const PVP_EXIT_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(1500);

/// How long the app stays when it quits from a lobby: its connection says
/// that it closes once the other side has what it was sent, a round trip
/// and a little more.
const LOBBY_CLOSES: std::time::Duration = std::time::Duration::from_millis(400);

pub(super) fn copy_html_to_clipboard(text: String, html: String) {
    tokio::task::spawn_blocking(move || match arboard::Clipboard::new() {
        Ok(mut cb) => {
            if let Err(e) = cb.set_html(html.as_str(), Some(text.as_str())) {
                log::warn!("clipboard set_html failed: {e}");
                // Keep the established plain-text copy useful even on a
                // clipboard backend that cannot publish HTML.
                if let Err(e) = cb.set_text(text) {
                    log::warn!("clipboard set_text fallback failed: {e}");
                }
            }
        }
        Err(e) => log::warn!("clipboard open failed: {e}"),
    });
}

pub(super) fn copy_image_to_clipboard(img: image::RgbaImage) {
    let (width, height) = (img.width() as usize, img.height() as usize);
    let bytes = img.into_raw();
    tokio::task::spawn_blocking(move || match arboard::Clipboard::new() {
        Ok(mut cb) => {
            let data = arboard::ImageData {
                width,
                height,
                bytes: bytes.into(),
            };
            if let Err(e) = cb.set_image(data) {
                log::warn!("clipboard set_image failed: {e}");
            }
        }
        Err(e) => log::warn!("clipboard open failed: {e}"),
    });
}

/// Open a path in the OS file manager / default handler, logging on failure.
/// Shared by the per-tab `OpenPath` effects.
pub(super) fn open_path(path: impl AsRef<std::path::Path>) -> iced::Task<Message> {
    let path = path.as_ref();
    if let Err(e) = open::that(path) {
        log::error!("open {}: {e}", path.display());
    }
    iced::Task::none()
}

/// Open an external link with the OS's default handler.
pub(super) fn open_url(url: &str) -> iced::Task<Message> {
    if let Err(e) = open::that(url) {
        log::warn!("open url {url}: {e}");
    }
    iced::Task::none()
}

/// Reveal a file in the OS file manager with the file itself selected,
/// rather than opening its containing folder anonymously. Shared by the
/// per-tab `RevealPath` effects (replays, saves).
pub(super) fn reveal_path(path: impl AsRef<std::path::Path>) -> iced::Task<Message> {
    // opener::reveal blocks until the platform helper finishes; run it off
    // the update loop so a wedged file manager can't stall the UI.
    let path = path.as_ref().to_path_buf();
    std::thread::spawn(move || {
        if let Err(e) = opener::reveal(&path) {
            log::error!("reveal {}: {e}", path.display());
        }
    });
    iced::Task::none()
}

impl App {
    /// Refresh Discord rich-presence + drain any Discord-initiated
    /// join secret. Called from the 1 Hz tick.
    pub(super) fn handle_discord_tick(&mut self) {
        // Stamp / clear the session-start wall clock based on
        // whether a session is currently active.
        match (self.session.active(), &self.session_started_at) {
            (Some(_), None) => self.session_started_at = Some(std::time::SystemTime::now()),
            (None, Some(_)) => self.session_started_at = None,
            _ => {}
        }

        // Discord "Join Game" handoff: the peer accepted our
        // invite, Discord handed us their link code as the join
        // secret. Drop it into the play tab + jump to it.
        if self.discord.has_current_join_secret() {
            if let Some(secret) = self.discord.take_current_join_secret() {
                log::info!("discord: accepted join with link code");
                self.play.adopt_link_code(secret);
                self.tab = Tab::Play;
            }
        }

        let activity = self.derive_discord_activity();
        self.discord.set_current_activity(Some(activity));
    }

    /// Derive the current Discord activity from app state. Maps
    /// roughly:
    ///   * PvP session active  → make_in_progress_activity
    ///   * Single-player active → make_single_player_activity
    ///   * Replay active        → make_base_activity(None)
    ///   * Netplay lobby (both peers connected) → in_lobby
    ///   * Netplay connecting/negotiating       → looking
    ///   * Otherwise → make_base_activity(current game info)
    fn derive_discord_activity(&self) -> discord::activity::Activity {
        let lang = &self.config.language;
        let game_info = self
            .loadout
            .game()
            .map(|g| discord::make_game_info(g, lang));

        if let Some(active) = self.session.active() {
            let start = self.session_started_at.unwrap_or_else(std::time::SystemTime::now);
            return if active.is::<session::replay::ReplaySession>() {
                discord::make_base_activity(None)
            } else if active.is::<session::singleplayer::SinglePlayerSession>() {
                discord::make_single_player_activity(start, lang, game_info)
            } else {
                discord::make_in_progress_activity(start, lang, game_info)
            };
        }

        match &self.netplay.phase {
            netplay::Phase::Lobby { ident } => discord::make_in_lobby_activity(ident, lang, game_info),
            netplay::Phase::Connecting { ident, .. } | netplay::Phase::Negotiating { ident } => {
                discord::make_looking_activity(ident, lang, game_info)
            }
            netplay::Phase::Idle | netplay::Phase::Failed { .. } => discord::make_base_activity(game_info),
        }
    }

    /// Set the main window's minimum size for what it shows now. Winit
    /// grows a window that is smaller than its new minimum, so coming
    /// back from a match shrunk to one DS screen brings the menus back
    /// at a usable size.
    pub(super) fn sync_min_size(&self) -> iced::Task<Message> {
        let in_session = self.screen_key() == ScreenKey::Session;
        let (w, h) = crate::window::min_size(in_session, self.config.ui_scale);
        iced::window::set_min_size(self.main_window, Some(iced::Size::new(w, h)))
    }

    pub(super) fn update_window(&mut self, id: iced::window::Id, ev: iced::window::Event) -> iced::Task<Message> {
        if let Some(task) = self.game_window_event(id, &ev) {
            return task;
        }
        if id != self.main_window {
            return iced::Task::none();
        }
        match ev {
            iced::window::Event::Opened { size, .. } => {
                sango_ui::widgets::set_window_size(size);
                // The window came up, so the geometry we
                // launched with is presentable — disarm the
                // safe mode `main::restore_window_size` armed
                // on disk before the window was built.
                if self.config.window_geometry_unverified {
                    self.config.window_geometry_unverified = false;
                    self.persist_config();
                }
                // What this window's DPI scale is decides how
                // large it may get before its surface outgrows
                // the GPU — see `WindowScaleQueried`. Nothing
                // else about the opened size is second-guessed:
                // a window bigger than the monitor it landed on
                // is a legitimate thing to want (spanning two
                // displays, say), and the only size we're in a
                // position to refuse is one that can't be drawn
                // at all.
                let scale = iced::window::scale_factor(id).map(move |scale| Message::WindowScaleQueried { id, scale });
                // Swap iced's single 512 px icon for the exe's hand-made
                // small sizes (title bar, taskbar); see `win_icon`.
                #[cfg(target_os = "windows")]
                let scale = iced::Task::batch([
                    scale,
                    iced::window::run(id, |w| crate::platform::win_icon::apply_exe_icon(w)).discard(),
                ]);
                return scale;
            }
            iced::window::Event::Resized(size) => {
                sango_ui::widgets::set_window_size(size);
                // The Resized size could be either a user-driven
                // resize or the result of maximize/unmaximize.
                // We need is_maximized to decide whether to keep
                // it as the restore size, so query it and finish
                // the bookkeeping in WindowMaximizedQueried.
                return iced::window::is_maximized(id)
                    .map(move |maximized| Message::WindowMaximizedQueried { size, maximized });
            }
            iced::window::Event::Moved(point) => {
                // Only remember position while fullscreen.
                // Entering fullscreen parks the window at its
                // monitor's origin and fires Moved (with
                // fullscreen already set, see C::Fullscreen) —
                // so the persisted value identifies the
                // fullscreen monitor for the next launch.
                // Windowed positions are deliberately not
                // persisted: restoring an exact x/y is janky on
                // multi-monitor setups (saved coords can land
                // off-screen or on the wrong display).
                if self.config.fullscreen {
                    self.config.last_window_position = Some((point.x, point.y));
                    self.persist_config();
                }
            }
            iced::window::Event::Rescaled(scale) => {
                // Moved to a monitor with another DPI scale: sprites
                // sized to whole pixels re-pick their multiple.
                sango_ui::widgets::set_window_scale(scale);
            }
            iced::window::Event::CloseRequested => {
                return self.quit();
            }
            _ => {}
        }
        iced::Task::none()
    }

    pub(super) fn quit(&mut self) -> iced::Task<Message> {
        if self.exit_pending {
            return iced::Task::none();
        }
        // Complete any queued config write before the runtime
        // tears down (Drop also flushes, as the backstop for the
        // window-close exit path).
        self.config_writer.flush();
        if let Some(done) = self.session.request_app_close() {
            self.exit_pending = true;
            iced::Task::perform(
                async move {
                    let _ = tokio::time::timeout(PVP_EXIT_TIMEOUT, done).await;
                },
                |_| Message::Exit,
            )
        } else if self.connecting_or_in_lobby() {
            // Leave as the Leave button does, and stay until the opponent
            // has heard it: the connection closes from the runtime's tasks.
            self.exit_pending = true;
            self.netplay.disconnect();
            iced::Task::perform(tokio::time::sleep(LOBBY_CLOSES), |_| Message::Exit)
        } else {
            iced::exit()
        }
    }

    /// Whether netplay is up or coming up: connecting, in the lobby, or
    /// making the match.
    fn connecting_or_in_lobby(&self) -> bool {
        self.netplay.handoff_pending()
            || !matches!(
                self.netplay.phase,
                netplay::Phase::Idle | netplay::Phase::Failed { .. }
            )
    }
}
