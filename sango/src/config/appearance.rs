//! The look and the game's windows: where the game is drawn, how the
//! other player's screen is shown, and the theme and accent color.

use serde::{Deserialize, Serialize};

/// Where the game is drawn during a session: in the main window, as
/// always, or in windows of its own with nothing but the game in them
/// (for frame generation and fullscreen on another monitor).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum GameWindow {
    #[default]
    Main,
    /// Both screens in one window of their own.
    OneWindow,
    /// The top and bottom screens each in a window of their own.
    TwoWindows,
}

/// Where a game window was left, to open it there again.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Default, Debug)]
pub struct GameWindowPlace {
    /// Logical position of the window's top-left corner.
    pub position: Option<(f32, f32)>,
    /// Logical size, windowed.
    pub size: Option<(f32, f32)>,
    pub fullscreen: bool,
}

/// How the second player's screen is presented during modes that render
/// both perspectives (replay playback and training).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum OpponentView {
    /// Do not render the other perspective.
    #[default]
    Off,
    /// Float the other perspective over the main screen.
    PictureInPicture,
    /// Give both perspectives equal top/bottom panes.
    StackVertically,
    /// Give both perspectives equal left/right panes.
    StackHorizontally,
}

impl OpponentView {
    /// Every view in the order menus, chips and pickers list them.
    /// Alt+1 to Alt+4 follow it too. Saved configs store the name, so
    /// this order never changes what a config means.
    pub const ORDER: [OpponentView; 4] = [
        OpponentView::Off,
        OpponentView::PictureInPicture,
        OpponentView::StackVertically,
        OpponentView::StackHorizontally,
    ];

    /// The digit of this view's Alt shortcut: its place in [`Self::ORDER`], from 1.
    pub fn shortcut_digit(self) -> u8 {
        let i = Self::ORDER.iter().position(|v| *v == self).unwrap_or(0);
        b'1' + i as u8
    }

    /// The view Alt plus this digit picks, if any.
    pub fn from_shortcut_digit(digit: u8) -> Option<OpponentView> {
        Self::ORDER.get(usize::from(digit.checked_sub(b'1')?)).copied()
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
}

/// Which color the UI chrome runs in — the palette `primary` that
/// paints CTA buttons, panel frames, glows, and the cyberworld
/// backdrop. The structure never changes; only the accent swaps.
/// Colors live in `theme::accent_color` (per dark/light shade),
/// this enum is just the persisted choice.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum AccentColor {
    #[default]
    TangoGreen,
    MegaManBlue,
    ProtoManRed,
    RollPink,
    GutsManYellow,
    /// Was `BassGold` before Bass went to his canon violet (the gold
    /// moved to GutsMan); the alias keeps existing configs loading.
    #[serde(alias = "BassGold")]
    BassPurple,
}

impl std::fmt::Display for ThemeMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
        })
    }
}
