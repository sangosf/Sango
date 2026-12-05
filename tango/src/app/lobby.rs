//! Lobby settings, compatibility, and handoff into a live session.

use super::{App, Message, RomAction};
use crate::{netplay, session};

impl App {
    /// Re-apply the lobby's default match-type policy
    /// ([`netplay::State::apply_default_match_type`]) for the current
    /// game, with this family's remembered pick from
    /// [`crate::config::Config::last_match_type_per_family`].
    ///
    /// Called any time the current game or lobby state could have
    /// changed in a way that affects the right default: on Connect
    /// (cancel_and_renew wiped the lobby), on selection change,
    /// and defensively inside `resend_settings_if_lobby`.
    pub(super) fn apply_default_match_type(&mut self) {
        let Some(game) = self.loadout.game() else { return };
        let family = game.family_and_variant().0;
        let remembered = self.config.last_match_type_per_family.get(family).copied();
        self.netplay
            .apply_default_match_type(family, game.family.match_types, remembered);
    }

    /// Both sides have exchanged StartMatch: drain the lobby-side state
    /// into a `PreMatchData` and kick off async PvP setup. The lobby pump
    /// has been cancel-signaled; `spawn_pvp` polls the receiver-handoff
    /// slot until it releases ownership. On success we land back in
    /// `Message::PvpSessionBuilt`, carrying the handoff's ticket so the
    /// lobby can tell an abandoned build (the user left mid-build, which
    /// is always allowed) from a live one.
    pub(super) fn start_pvp_handoff(&mut self) -> iced::Task<Message> {
        self.verify_roms_then(RomAction::StartMatch)
    }

    pub(super) fn start_verified_pvp_handoff(&mut self) -> iced::Task<Message> {
        let spectator_password = self.netplay.lobby.spectator_password.clone();
        let Some((ticket, pre_match)) = self.netplay.take_pre_match() else {
            return iced::Task::none();
        };
        let scanners = self.scanners.clone();
        let config = self.config.clone();
        let audio_binder = self.audio_binder.clone();
        iced::Task::perform(
            async move { session::spawn_pvp(scanners, config, audio_binder, pre_match, spectator_password).await },
            move |result| Message::PvpSessionBuilt(ticket, std::sync::Arc::new(std::sync::Mutex::new(Some(result)))),
        )
    }

    /// This side's live spectating choices: the config's, with this
    /// lobby's own password hash. What
    /// [`netplay::LobbyState::spectators`] is kept in step with.
    pub(super) fn spectators_from_config(&self) -> tango_net_protocol::control::Spectators {
        tango_net_protocol::control::Spectators {
            hidden: self.config.spectate_dont_allow,
            public_preset: self.config.spectate_public_preset,
            password_preset: self.config.spectate_password_preset,
            password: self.netplay.lobby.spectators.password,
            public_shown: self.config.spectate_shown(),
            password_shown: self.config.spectate_password_shown(),
        }
    }

    /// A match being played that spectators can watch: this player's
    /// spectator settings, as now, to the relay (and so its viewers and
    /// the public list).
    pub(super) fn send_spectator_settings_mid_match(&mut self) {
        let shown = self.config.spectate_shown();
        let password_shown = self.config.spectate_password_shown();
        let hidden = self.config.spectate_dont_allow;
        let Some(info) = self.session.pvp_panes.as_mut().and_then(|p| p.spectate.as_mut()) else {
            return;
        };
        let Some(sender) = info.settings.as_ref() else { return };
        // As at the match's start: a revealed setup shows to spectators
        // too, and the password shows what everyone sees.
        let setup = if info.blind_setup { 0 } else { tango_match::spectator::SETUP };
        sender.send(shown | setup, password_shown | shown | setup, hidden);
        info.listed = !hidden && !info.remote_hidden;
    }

    /// Run the lobby's follow-up ([`netplay::State::reconcile`]) — only
    /// meaningful while netplay is in Lobby phase; outside that this
    /// returns `Task::none()`. Pushes our current Settings (deduped),
    /// unreadies us if the verdict is no longer Compatible, and fetches a
    /// package the opponent uses that isn't here, from the mod list. Called after every
    /// netplay report and every Play-tab dispatch.
    pub(super) fn resend_settings_if_lobby(&mut self) -> iced::Task<Message> {
        if !matches!(self.netplay.phase, netplay::Phase::Lobby { .. }) {
            return iced::Task::none();
        }
        self.apply_default_match_type();
        let missing = {
            let (loadout, config, scanners) = (&self.loadout, &self.config, &self.scanners);
            self.netplay.reconcile(
                |lobby| crate::tabs::play::loadout_strip::local_settings(loadout, config, lobby),
                |local, remote| scanners.compatibility_facts(local, remote),
            )
        };
        // Idempotent: the download tracker ignores a key already in
        // flight, and this fires on every lobby state change.
        let Some(key) = missing else {
            return iced::Task::none();
        };
        log::info!("lobby needs {} {}, fetching", key.0, key.1);
        self.install_package(key)
    }

    pub(super) fn update_netplay(&mut self, delivery: netplay::Delivery) -> iced::Task<Message> {
        // A re-delivery of an already-applied report: nothing left
        // in the cell (see `netplay::Delivery`).
        let Some(incoming) = delivery.take() else {
            return iced::Task::none();
        };
        // Always reconcile after a report: this covers the
        // Negotiating → Lobby transition (first announce) and
        // lobby-state mutations. The dedupe inside
        // `send_local_settings` makes unchanged dispatches a no-op.
        let was_lobby = matches!(self.netplay.phase, netplay::Phase::Lobby { .. });
        let event = self.netplay.apply(incoming);
        let task = match event {
            Some(netplay::Event::MatchReady) => self.start_pvp_handoff(),
            None => iced::Task::none(),
        };
        let became_lobby = !was_lobby && matches!(self.netplay.phase, netplay::Phase::Lobby { .. });
        // Opponent just completed the handshake — flash the
        // taskbar / bounce the dock so the lobby host
        // notices even if Tango isn't focused. No-op if the
        // window is already focused (per iced docs).
        let attention = if became_lobby {
            iced::window::latest()
                .and_then(|id| iced::window::request_user_attention(id, Some(iced::window::UserAttention::Critical)))
        } else {
            iced::Task::none()
        };
        let followup = self.resend_settings_if_lobby();
        iced::Task::batch([task, followup, attention])
    }

    pub(super) fn finish_pvp_handoff(
        &mut self,
        ticket: netplay::HandoffTicket,
        result: anyhow::Result<session::Launch>,
    ) -> iced::Task<Message> {
        // An abandoned or failed build comes back `None`: the lobby parks
        // a failure in its sticky status line, and dropping an abandoned
        // launch stops and joins its workers.
        let result = result.map_err(|e| format!("{e:#}"));
        if let Some(launch) = self.netplay.complete_handoff(ticket, result) {
            self.session.install(launch, &self.audio_binder, &self.config);
        }
        iced::Task::none()
    }
}
