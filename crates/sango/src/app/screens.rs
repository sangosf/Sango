//! Which screen is up, the window title, and the [`App`]'s
//! subscription.

use super::*;

impl App {
    pub(super) fn sf3_roms_ready(&self) -> bool {
        self.library_scan == LibraryScan::Complete
            && self.scanners.roms.read().sf3_complete(&self.config.roms_path())
    }

    pub(super) fn shows_welcome(&self) -> bool {
        self.library_scan.shows_welcome(self.config.shows_first_launch(), self.sf3_roms_ready())
    }

    pub(super) fn main_ready(&self) -> bool {
        !self.config.shows_first_launch() && self.sf3_roms_ready()
    }

    pub fn title(&self, id: iced::window::Id) -> String {
        self.game_window_title(id)
            .unwrap_or_else(|| t!(&self.config.language, "window-title"))
    }

    /// What `view` is fundamentally showing right now. A change
    /// across an `update` dispatch means the screen was swapped
    /// wholesale — the trigger for [`App::screen_enter`].
    pub(super) fn screen_key(&self) -> ScreenKey {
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
    /// Whether a match, a watch, a replay or a search or lobby is going:
    /// what the setup screens must not cover.
    pub(super) fn match_going(&self) -> bool {
        self.session.is_active()
            || self.pending_watch.is_some()
            || !matches!(self.netplay.phase, netplay::Phase::Idle | netplay::Phase::Failed { .. })
    }

    pub(super) fn lobby_on_screen(&self) -> bool {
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
        // Elsewhere, the list now and then, for the Spectate tab's dot: a
        // new match being played puts it up.
        if main_ready && self.tab != Tab::Spectate && !self.session.is_active() {
            subs.push(
                iced::time::every(std::time::Duration::from_secs(10))
                    .map(|_| Message::Spectate(tabs::spectate::Message::Refresh)),
            );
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
