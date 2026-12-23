//! The game in windows of its own: during a session, with the Graphics
//! setting [`GameWindow`](crate::config::GameWindow) on, the main
//! console's screens are drawn in one or two windows that hold nothing
//! else, so frame generation sees only the game and each can go
//! fullscreen on a monitor of its own. The main window keeps the
//! session's controls and says where the game went. Closing a game
//! window brings the game back to the main window until the session ends.

use super::{App, Message};
use crate::config::{GameWindow, GameWindowPlace};
use crate::session::view::GameScreen;

/// An open game window.
#[derive(Debug, Clone)]
pub(super) struct Open {
    pub id: iced::window::Id,
    pub screen: GameScreen,
}

/// The game windows' bookkeeping.
#[derive(Debug, Default)]
pub(super) struct State {
    pub open: Vec<Open>,
    /// The player closed a game window this session: the game is back
    /// in the main window until the session ends.
    pub dismissed: bool,
}

/// Where each screen's window keeps its place in the config.
fn place_slot(screen: GameScreen) -> usize {
    match screen {
        GameScreen::Bottom => 1,
        GameScreen::Both | GameScreen::Top => 0,
    }
}

const DEFAULT_SIZE: (f32, f32) = (768.0, 576.0);
const MIN_SIZE: (f32, f32) = (128.0, 96.0);

impl App {
    /// The screens that want a window of their own right now.
    fn wanted_game_windows(&self) -> Vec<GameScreen> {
        // The setting lives in the Debug tab and only applies while
        // that tab is shown.
        if !self.session.is_active() || self.game_windows.dismissed || !self.config.show_debug_tab {
            return Vec::new();
        }
        match self.config.game_window {
            GameWindow::Main => Vec::new(),
            GameWindow::OneWindow => vec![GameScreen::Both],
            GameWindow::TwoWindows => vec![GameScreen::Top, GameScreen::Bottom],
        }
    }

    /// The game is drawn in windows of its own, not the main window.
    pub(super) fn game_elsewhere(&self) -> bool {
        !self.game_windows.open.is_empty()
    }

    /// Opens and closes game windows to match the session and the
    /// setting. Run after every message.
    pub(super) fn sync_game_windows(&mut self) -> iced::Task<Message> {
        if !self.session.is_active() {
            self.game_windows.dismissed = false;
        }
        let wanted = self.wanted_game_windows();
        let open: Vec<GameScreen> = self.game_windows.open.iter().map(|w| w.screen).collect();
        if wanted == open {
            return iced::Task::none();
        }
        let mut tasks: Vec<iced::Task<Message>> = self
            .game_windows
            .open
            .drain(..)
            .map(|w| iced::window::close::<Message>(w.id))
            .collect();
        for screen in wanted {
            let place = self.config.game_window_places[place_slot(screen)];
            let (id, opened) = iced::window::open(game_window_settings(place));
            self.game_windows.open.push(Open { id, screen });
            tasks.push(opened.discard());
            if place.fullscreen {
                tasks.push(iced::window::set_mode(id, iced::window::Mode::Fullscreen));
            }
        }
        iced::Task::batch(tasks)
    }

    /// The game window `id`, if it is one.
    fn game_window(&self, id: iced::window::Id) -> Option<&Open> {
        self.game_windows.open.iter().find(|w| w.id == id)
    }

    /// A window event for a game window, handled; `None` for the main
    /// window's.
    pub(super) fn game_window_event(
        &mut self,
        id: iced::window::Id,
        ev: &iced::window::Event,
    ) -> Option<iced::Task<Message>> {
        let screen = self.game_window(id)?.screen;
        let slot = place_slot(screen);
        match ev {
            iced::window::Event::CloseRequested => {
                // Back to the main window for the rest of this session.
                self.game_windows.dismissed = true;
                return Some(self.sync_game_windows());
            }
            iced::window::Event::Moved(point) => {
                self.config.game_window_places[slot].position = Some((point.x, point.y));
                self.persist_config();
            }
            iced::window::Event::Resized(size) => {
                // A fullscreen window's size is its monitor's: kept apart.
                if !self.config.game_window_places[slot].fullscreen {
                    self.config.game_window_places[slot].size = Some((size.width, size.height));
                    self.persist_config();
                }
            }
            _ => {}
        }
        Some(iced::Task::none())
    }

    /// F11 or Alt+Enter in a game window: fullscreen on its monitor, or back.
    pub(super) fn toggle_game_window_fullscreen(&mut self, id: iced::window::Id) -> iced::Task<Message> {
        let Some(screen) = self.game_window(id).map(|w| w.screen) else {
            return iced::Task::none();
        };
        let place = &mut self.config.game_window_places[place_slot(screen)];
        place.fullscreen = !place.fullscreen;
        let mode = if place.fullscreen {
            iced::window::Mode::Fullscreen
        } else {
            iced::window::Mode::Windowed
        };
        self.persist_config();
        iced::window::set_mode(id, mode)
    }

    /// A game window's title.
    pub(super) fn game_window_title(&self, id: iced::window::Id) -> Option<String> {
        let lang = &self.config.language;
        let key = match self.game_window(id)?.screen {
            GameScreen::Both => "game-window-title",
            GameScreen::Top => "game-window-title-top",
            GameScreen::Bottom => "game-window-title-bottom",
        };
        Some(crate::i18n::t(lang, key))
    }

    /// A game window's contents, with the session's input.
    pub(super) fn game_window_content(&self, id: iced::window::Id) -> Option<iced::Element<'_, Message>> {
        let screen = self.game_window(id)?.screen;
        let view = crate::session::view::game_window_view(self.session_ctx(), screen);
        let view = iced::Element::from(
            iced::widget::mouse_area(view)
                .on_move(|_| crate::session::Message::MouseMoved)
                .interaction(crate::session::view::idle_cursor(&self.session)),
        )
        .map(Message::Session);
        let replay_speed = self
            .session
            .active_as::<crate::session::replay::ReplaySession>()
            // A replay shown as a match takes no replay keys.
            .filter(|_| self.session.match_look.is_none())
            .map(|replay| replay.speed());
        let input = super::view::session_input(replay_speed);
        Some(
            crate::platform::input_capture::InputCapture::new(view, move |event| {
                use iced::keyboard::key::{Code, Physical};
                if let crate::platform::input_capture::Input::Keyboard(iced::keyboard::Event::KeyPressed {
                    physical_key,
                    modifiers,
                    repeat: false,
                    ..
                }) = &event
                {
                    let f11 = matches!(physical_key, Physical::Code(Code::F11));
                    let alt_enter = modifiers.alt() && matches!(physical_key, Physical::Code(Code::Enter));
                    if f11 || alt_enter {
                        return Some(Message::GameWindowFullscreen(id));
                    }
                }
                input(event)
            })
            .into(),
        )
    }
}

/// How a game window opens: where it was left, with a title bar to move
/// and size it by (fullscreen drops it).
fn game_window_settings(place: GameWindowPlace) -> iced::window::Settings {
    let (w, h) = place.size.unwrap_or(DEFAULT_SIZE);
    iced::window::Settings {
        size: iced::Size::new(w.max(MIN_SIZE.0), h.max(MIN_SIZE.1)),
        min_size: Some(iced::Size::new(MIN_SIZE.0, MIN_SIZE.1)),
        position: match place.position {
            Some((x, y)) => iced::window::Position::Specific(iced::Point::new(x, y)),
            None => iced::window::Position::Default,
        },
        icon: crate::load_window_icon(),
        ..iced::window::Settings::default()
    }
}
