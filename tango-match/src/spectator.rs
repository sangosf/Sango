//! What a live match's viewer may see of each player's own screens.
//!
//! Each player decides what spectators see of *their* console (their
//! Custom Screen, hand, Noise number, Lock-On); a viewer who has that
//! player's password sees everything. The viewer's display pair carries
//! a [`Hiding`] and the game's support hides the rest on that pair only,
//! by display and sound alone: what the battle reads never changes, so
//! the viewer's emulation stays the match's.

use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};

/// The viewer's choice for what stands where a player's hidden Noise
/// number would.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum HiddenNoise {
    /// Question marks, their decimal changing as the game's would.
    #[default]
    QuestionMarks,
    /// The range its colour stands for ("<50%", "<200%", ">200%").
    Ranges,
    /// Nothing: the box's colour alone.
    ColourOnly,
}

/// The viewer's battle camera (the pause screen's setting, which moves
/// the camera when Mega Man steps forward to use a card): each player's
/// own, or one for both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CameraOverride {
    #[default]
    DontOverride,
    Normal,
    Side,
    Off,
}

impl CameraOverride {
    /// The game's value for it (0 Normal, 1 Side, 2 Off), if any.
    pub fn value(self) -> Option<u8> {
        match self {
            Self::DontOverride => None,
            Self::Normal => Some(0),
            Self::Side => Some(1),
            Self::Off => Some(2),
        }
    }
}

/// The Custom Screen (a console's bottom screen during battle) and its
/// sounds.
pub const CUSTOM_SCREEN: u32 = 1 << 0;
/// When the player is done with the Custom Screen (their top screen
/// changing on OK). Always shown while the Custom Screen is, and while
/// [`HAND_WHEN_DONE`] is.
pub const CUSTOM_DONE: u32 = 1 << 1;
/// The cards in hand (the card bar: picture, name, damage).
pub const HAND: u32 = 1 << 2;
/// How many cards are in hand.
pub const HAND_COUNT: u32 = 1 << 3;
/// The class of the cards in hand (the colour of the count's squares).
pub const CARD_CLASS: u32 = 1 << 4;
/// The Lock-On reticule on the target, and its sound.
pub const LOCK_ON: u32 = 1 << 5;
/// The Lock-On type (the arrows beside Mega Man), and its sound.
pub const LOCK_ON_TYPE: u32 = 1 << 6;
/// The Noise Gauge's number (its colour always shows).
pub const NOISE_NUMBER: u32 = 1 << 7;
/// The card bar (cards, count, class) once the player is done with the
/// Custom Screen, until it closes: it shows the cards just picked.
pub const HAND_WHEN_DONE: u32 = 1 << 8;
/// The player's pad and touch in the viewer's input display while their
/// Custom Screen is open (hidden, they stay as they were when it
/// opened): button presses there tell the cards picked. Always shown
/// while the Custom Screen is.
pub const INPUTS_IN_CUSTOM: u32 = 1 << 9;
/// The player's setup (their folder and the rest of what their save goes
/// into battle with), in the viewer's setup drawer. Always shown when
/// they reveal their setup to their opponent (the lobby's "Reveal
/// setup"), whatever their spectator settings say.
pub const SETUP: u32 = 1 << 10;
/// Every item above.
pub const EVERYTHING: u32 = 0x7ff;

/// Per player (P1, P2): which of the items above a viewer is shown.
/// Shared with the game's support on the viewer's pair, which reads it
/// every frame, so a change takes effect at once.
#[derive(Debug)]
pub struct Hiding {
    shown: [AtomicU32; 2],
    /// Per player, what stands where a hidden card's name would (set
    /// once from their packages; unset, the game's support picks).
    labels: [std::sync::OnceLock<String>; 2],
    /// The viewer's choice for a hidden Noise number ([`HiddenNoise`]).
    hidden_noise: AtomicU8,
    /// The viewer's battle camera: 0 each player's own, else the game's
    /// value + 1 ([`CameraOverride`]).
    camera: AtomicU8,
}

impl Hiding {
    pub fn new(shown: [u32; 2]) -> Self {
        Self {
            shown: shown.map(|s| AtomicU32::new(normalize(s))),
            labels: Default::default(),
            hidden_noise: Default::default(),
            camera: Default::default(),
        }
    }

    pub fn set(&self, player: usize, shown: u32) {
        self.shown[player.min(1)].store(normalize(shown), Ordering::Relaxed);
    }

    /// What stands where `player`'s hidden card's name would (once).
    pub fn set_label(&self, player: usize, label: &str) {
        let _ = self.labels[player.min(1)].set(label.to_owned());
    }

    pub fn label(&self, player: usize) -> Option<&str> {
        self.labels[player.min(1)].get().map(String::as_str)
    }

    pub fn set_hidden_noise(&self, hidden: HiddenNoise) {
        self.hidden_noise.store(hidden as u8, Ordering::Relaxed);
    }

    pub fn hidden_noise(&self) -> HiddenNoise {
        match self.hidden_noise.load(Ordering::Relaxed) {
            1 => HiddenNoise::Ranges,
            2 => HiddenNoise::ColourOnly,
            _ => HiddenNoise::QuestionMarks,
        }
    }

    pub fn set_camera(&self, camera: CameraOverride) {
        self.camera.store(camera.value().map_or(0, |v| v + 1), Ordering::Relaxed);
    }

    /// The camera value to put in both consoles, if overridden.
    pub fn camera(&self) -> Option<u8> {
        self.camera.load(Ordering::Relaxed).checked_sub(1)
    }

    /// What a viewer is shown of `player`'s screens.
    pub fn shown(&self, player: usize) -> u32 {
        self.shown[player.min(1)].load(Ordering::Relaxed)
    }

    /// Whether `item` of `player`'s screens is hidden.
    pub fn hides(&self, player: usize, item: u32) -> bool {
        self.shown(player) & item == 0
    }
}

/// The rules between items: the Custom Screen shown, or the cards when
/// done with it, show when its player is done with it too; the Custom
/// Screen shown shows the inputs on it too (so an older Sango's "show
/// everything", without the inputs' bit, shows them).
pub fn normalize(shown: u32) -> u32 {
    let mut s = shown & EVERYTHING;
    if s & (CUSTOM_SCREEN | HAND_WHEN_DONE) != 0 {
        s |= CUSTOM_DONE;
    }
    if s & CUSTOM_SCREEN != 0 {
        s |= INPUTS_IN_CUSTOM;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_custom_screen_shown_shows_done_too() {
        let h = Hiding::new([CUSTOM_SCREEN, 0]);
        assert!(!h.hides(0, CUSTOM_DONE));
        assert!(h.hides(1, CUSTOM_DONE));
        h.set(1, EVERYTHING);
        assert!(!h.hides(1, NOISE_NUMBER));
    }
}
