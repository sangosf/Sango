//! Netplay and spectators: what each spectator preset shows, what this
//! player's spectators see, and the relay policy.

use super::Config;
use serde::{Deserialize, Serialize};

/// What a preset shows spectators without the password, item by item.
pub fn preset_shown(preset: sango_net_protocol::control::SpectatorPreset) -> u32 {
    use sango_match::spectator as s;
    use sango_net_protocol::control::SpectatorPreset as P;
    match preset {
        P::ShowNothing => 0,
        // Everything but the Custom Screen itself, the cards picked in
        // it (shown once done with it) and the presses that pick them.
        // The setup is more than the hand: not with it either.
        P::ShowHand => s::EVERYTHING & !s::CUSTOM_SCREEN & !s::HAND_WHEN_DONE & !s::INPUTS_IN_CUSTOM & !s::SETUP,
        P::ShowEverything => s::EVERYTHING,
    }
}

/// Marks what spectators see as saved by a build that knows every item
/// (the setup one too), so an older build's "everything" isn't read into
/// it. Never sent: [`sango_match::spectator::normalize`] drops it.
pub const SHOWN_SAVED: u32 = 1 << 31;

/// The preset that shows exactly `shown`, if one does.
pub fn preset_of(shown: u32) -> Option<sango_net_protocol::control::SpectatorPreset> {
    use sango_net_protocol::control::SpectatorPreset as P;
    [P::ShowNothing, P::ShowHand, P::ShowEverything]
        .into_iter()
        .find(|&p| preset_shown(p) == sango_match::spectator::normalize(shown))
}

impl Config {
    /// What spectators without this player's password see.
    pub fn spectate_shown(&self) -> u32 {
        // "Show everything" saved before the inputs during the Custom
        // Screen (0x1ff) or the setup (0x3ff) were items: everything.
        // Not one saved since (marked): 0x3ff is everything but the
        // setup now.
        let saved = self.spectate_public_shown.map(|s| match s {
            s if s & SHOWN_SAVED != 0 => s,
            0x1ff | 0x3ff => sango_match::spectator::EVERYTHING,
            s => s,
        });
        sango_match::spectator::normalize(saved.unwrap_or_else(|| preset_shown(self.spectate_public_preset)))
    }

    /// Watching: what stands where a hidden Noise number would.
    pub fn spectate_hidden_noise(&self) -> sango_match::spectator::HiddenNoise {
        use sango_match::spectator::HiddenNoise;
        self.spectate_hidden_noise.unwrap_or(if self.spectate_noise_ranges {
            HiddenNoise::Ranges
        } else {
            HiddenNoise::QuestionMarks
        })
    }

    /// What spectators with this player's password see: what they choose
    /// for them, and always what everyone sees.
    pub fn spectate_password_shown(&self) -> u32 {
        let saved = self.spectate_password_shown.unwrap_or_else(|| preset_shown(self.spectate_password_preset));
        sango_match::spectator::normalize(saved | self.spectate_shown())
    }
}

/// Whether matchmaking connections may/must go through the TURN
/// relay. `Auto` lets ICE pick the best route (direct when possible,
/// relay as fallback); `Always` forces every candidate through the
/// relay (`ice_transport_policy = Relay`); `Never` strips the TURN
/// servers from the ICE config entirely, so only direct routes are
/// attempted.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum RelayMode {
    #[default]
    Auto,
    Always,
    Never,
}

impl RelayMode {
    /// The `use_relay` argument `tango_signaling::connect` expects.
    pub fn use_relay(self) -> Option<bool> {
        match self {
            RelayMode::Auto => None,
            RelayMode::Always => Some(true),
            RelayMode::Never => Some(false),
        }
    }
}
